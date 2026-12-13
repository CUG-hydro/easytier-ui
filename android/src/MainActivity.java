package io.github.kongdd.easytier;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.net.VpnService;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.text.InputType;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.IOException;

public final class MainActivity extends Activity implements SharedPreferences.OnSharedPreferenceChangeListener {
    private static final int VPN = 1;
    private SharedPreferences prefs;
    private TextView account, status;
    private EditText username, password;
    private LinearLayout login, management;
    private Button submit, connect, select, logout;
    private boolean busy;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("vpn", MODE_PRIVATE);
        // Earlier profiles and eight-hour tokens cannot be upgraded to device credentials.
        if (prefs.contains("profile") || prefs.contains("token")) prefs.edit().clear().apply();
        ScrollView page = new ScrollView(this);
        page.setFitsSystemWindows(true);
        LinearLayout panel = column();
        int margin = (int) (24 * getResources().getDisplayMetrics().density);
        panel.setPadding(margin, margin, margin, margin);
        page.addView(panel);
        setContentView(page);
        text(panel, "EasyTier UI · 管理员", 16);
        text(panel, "组网管理", 28);
        account = text(panel, "", 17);
        status = text(panel, "", 16);
        login = column();
        panel.addView(login);
        username = field("用户名（工号）", InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        password = field("密码", InputType.TYPE_TEXT_VARIATION_PASSWORD);
        password.setImeOptions(EditorInfo.IME_ACTION_DONE);
        password.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_DONE) return false;
            loadNetworks();
            return true;
        });
        submit = button(login, "登录", v -> loadNetworks());
        management = column();
        panel.addView(management);
        connect = button(management, "连接", v -> toggle());
        select = button(management, "选择组网", v -> loadNetworks());
        logout = button(management, "退出登录", v -> signOut());
        text(management, "后台设置", 18);
        text(management, "电池用量选「不受限制」，开机自动连接需启用「始终开启 VPN」。", 15);
        button(management, "应用设置", v -> startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.parse("package:" + getPackageName()))));
        button(management, "系统 VPN 设置", v -> startActivity(new Intent(Settings.ACTION_VPN_SETTINGS)));
        if (Build.VERSION.SDK_INT >= 33 && state == null) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 0);
        }
    }

    private LinearLayout column() {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        return layout;
    }

    private EditText field(String hint, int variation) {
        EditText field = new EditText(this);
        field.setHint(hint);
        field.setSingleLine(true);
        field.setInputType(InputType.TYPE_CLASS_TEXT | variation);
        login.addView(field);
        return field;
    }

    private TextView text(LinearLayout panel, String label, int size) {
        TextView view = new TextView(this);
        view.setText(label);
        view.setTextSize(size);
        view.setPadding(0, 24, 0, 32);
        panel.addView(view);
        return view;
    }

    private Button button(LinearLayout panel, String label, View.OnClickListener click) {
        Button button = new Button(this);
        button.setText(label);
        button.setOnClickListener(click);
        panel.addView(button);
        return button;
    }

    @Override protected void onStart() {
        super.onStart();
        prefs.registerOnSharedPreferenceChangeListener(this);
        render();
    }

    @Override protected void onStop() {
        prefs.unregisterOnSharedPreferenceChangeListener(this);
        super.onStop();
    }

    @Override public void onSharedPreferenceChanged(SharedPreferences prefs, String key) {
        render();
    }

    private void render() {
        boolean signedIn = prefs.contains("session");
        boolean active = TunnelService.isActive();
        String code = prefs.getString("code", "");
        account.setVisibility(signedIn ? View.VISIBLE : View.GONE);
        account.setText(prefs.getString("username", "") + (code.isEmpty() ? "" : " · " + code.substring(0, 8)));
        login.setVisibility(signedIn ? View.GONE : View.VISIBLE);
        management.setVisibility(signedIn ? View.VISIBLE : View.GONE);
        username.setEnabled(!busy);
        password.setEnabled(!busy);
        submit.setEnabled(!busy);
        connect.setVisibility(code.isEmpty() ? View.GONE : View.VISIBLE);
        connect.setEnabled(!busy);
        connect.setText(active ? "断开" : "连接");
        select.setEnabled(!busy && !active);
        logout.setEnabled(!busy);
        String hint = signedIn ? "请选择组网" : "请使用服务端账号登录";
        if (!active && prefs.getBoolean("resume", false)) hint = "组网已中断，请重新连接";
        else hint = prefs.getString("status", hint);
        status.setText(busy ? "正在获取组网…" : hint);
    }

    private void loadNetworks() {
        if (busy || TunnelService.isActive()) return;
        String saved = prefs.getString("session", null);
        String user = username.getText().toString().trim();
        String secret = password.getText().toString();
        if (saved == null && (user.isEmpty() || secret.isEmpty())) {
            status.setText("请输入用户名和密码");
            return;
        }
        busy = true;
        render();
        new Thread(() -> {
            String session = saved;
            try {
                if (session == null) session = NetworkApi.login(user, secret);
                String[] codes = NetworkApi.networks(session);
                String created = saved == null ? session : null;
                runOnUiThread(() -> signedIn(user, created, codes));
            } catch (SecurityException | IOException error) {
                runOnUiThread(() -> failed(error.getMessage(), error instanceof SecurityException));
                if (saved == null && session != null) NetworkApi.logout(session);
            }
        }).start();
    }

    private void signedIn(String user, String session, String[] codes) {
        if (isFinishing() || isDestroyed()) {
            if (session != null) new Thread(() -> NetworkApi.logout(session)).start();
            return;
        }
        busy = false;
        if (session != null) {
            password.setText("");
            prefs.edit().clear().putString("username", user).putString("session", session).apply();
        }
        render();
        choose(codes);
    }

    private void failed(String message, boolean rejected) {
        if (isFinishing() || isDestroyed()) return;
        busy = false;
        if (rejected) {
            prefs.edit().clear().apply();
            password.setText("");
        }
        render();
        status.setText(message);
    }

    private void choose(String[] codes) {
        if (codes.length == 0) {
            prefs.edit().remove("code").putString("status", "此账号暂无可管理的组网，请联系管理员").apply();
        } else if (codes.length == 1) {
            select(codes[0]);
        } else {
            new AlertDialog.Builder(this).setTitle("选择组网")
                    .setItems(codes, (dialog, index) -> select(codes[index])).show();
        }
    }

    private void select(String code) {
        prefs.edit().putString("code", code).putString("status", "等待连接").apply();
        toggle();
    }

    private void signOut() {
        String session = prefs.getString("session", null);
        prefs.edit().clear().apply();
        stopService(new Intent(this, TunnelService.class));
        username.setText("");
        if (session != null) new Thread(() -> NetworkApi.logout(session)).start();
    }

    private void toggle() {
        if (TunnelService.isActive()) {
            startService(new Intent(this, TunnelService.class).setAction(TunnelService.DISCONNECT));
            return;
        }
        Intent permission = VpnService.prepare(this);
        if (permission != null) startActivityForResult(permission, VPN);
        else connect();
    }

    private void connect() {
        startForegroundService(new Intent(this, TunnelService.class).setAction(TunnelService.CONNECT));
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == VPN && result == RESULT_OK) connect();
    }
}
