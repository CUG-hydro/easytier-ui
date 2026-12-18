package io.github.kongdd.easytier;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.net.VpnService;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.view.View;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.Toast;

import java.io.IOException;
import java.util.concurrent.ScheduledFuture;

public final class MainActivity extends Activity implements SharedPreferences.OnSharedPreferenceChangeListener {
    private static final int VPN = 1;
    private SharedPreferences prefs;
    private Dashboard screen;
    private EditText username, password;
    private ScheduledFuture<?> watch;
    private boolean busy;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("vpn", MODE_PRIVATE);
        // Earlier profiles and eight-hour tokens cannot be upgraded to device credentials.
        if (prefs.contains("profile") || prefs.contains("token")) prefs.edit().clear().apply();
        getWindow().setStatusBarColor(Dashboard.PAPER);
        getWindow().setNavigationBarColor(Dashboard.PAPER);
        getWindow().getDecorView().setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        screen = new Dashboard(this);
        username = screen.username;
        password = screen.password;
        if (state == null && prefs.contains("session") && !prefs.contains("code")) loadNetworks();
        if (Build.VERSION.SDK_INT >= 33 && state == null) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 0);
        }
    }

    void remote(String address) {
        if (TunnelService.localAddress() == null) return;
        Uri link = Uri.parse("rustdesk://connect/" + address);
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, link).setPackage("com.carriez.flutter_hbb"));
        } catch (ActivityNotFoundException | SecurityException unavailable) {
            new AlertDialog.Builder(this).setTitle("需要 RustDesk")
                    .setMessage("请在手机安装官方 RustDesk，并在电脑端开启「直接 IP 访问」。\n\n电脑地址：" + address)
                    .setPositiveButton("官网下载", (d, i) -> downloadRustDesk())
                    .setNeutralButton("复制 IP", (d, i) -> getSystemService(ClipboardManager.class)
                            .setPrimaryClip(ClipData.newPlainText("RustDesk", address)))
                    .setNegativeButton("取消", null).show();
        }
    }

    private void downloadRustDesk() {
        Uri url = Uri.parse("https://rustdesk.com/download");
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, url));
        } catch (ActivityNotFoundException unavailable) {
            Toast.makeText(this, url.toString(), Toast.LENGTH_LONG).show();
        }
    }

    void settings() {
        if (busy) return;
        String account = prefs.getString("username", "");
        String[] items = {"电池与后台运行", "系统 VPN 设置", "退出登录"};
        new AlertDialog.Builder(this).setTitle("账号  ·  " + account)
                .setItems(items, (dialog, index) -> {
                    if (index == 0) {
                        batterySettings();
                    } else if (index == 1) {
                        startActivity(new Intent(Settings.ACTION_VPN_SETTINGS));
                    } else {
                        signOut();
                    }
                }).show();
    }

    private void batterySettings() {
        Intent settings = new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.parse("package:" + getPackageName()));
        new AlertDialog.Builder(this).setTitle("保持后台连接")
                .setMessage("将电池用量设为「不受限制」。如需开机自动连接，请在系统 VPN 设置中启用「始终开启 VPN」。")
                .setPositiveButton("应用设置", (d, i) -> startActivity(settings))
                .setNegativeButton("取消", null).show();
    }

    @Override protected void onStart() {
        super.onStart();
        prefs.registerOnSharedPreferenceChangeListener(this);
        render();
        watch = TunnelService.watch(sample -> runOnUiThread(() -> {
            if (watch != null && TunnelService.localAddress() != null) screen.sample(sample);
        }));
    }

    @Override protected void onStop() {
        if (watch != null) {
            watch.cancel(false);
            watch = null;
        }
        prefs.unregisterOnSharedPreferenceChangeListener(this);
        super.onStop();
    }

    @Override public void onSharedPreferenceChanged(SharedPreferences prefs, String key) {
        render();
    }

    private void render() {
        boolean signedIn = prefs.contains("session");
        String hint = prefs.getString("status", signedIn ? "请选择组网" : "");
        if (!TunnelService.isActive() && prefs.getBoolean("resume", false)) {
            hint = "组网已中断，请重新连接";
        }
        screen.render(signedIn, busy, prefs.getString("code", ""), busy ? "正在获取组网…" : hint);
    }

    void loadNetworks() {
        if (busy || TunnelService.isActive()) return;
        String saved = prefs.getString("session", null);
        String user = username.getText().toString().trim();
        String secret = password.getText().toString();
        if (saved == null && (user.isEmpty() || secret.isEmpty())) {
            screen.message("请输入用户名和密码");
            return;
        }
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(password.getWindowToken(), 0);
        busy = true;
        render();
        new Thread(() -> {
            String session = saved;
            try {
                if (session == null) session = NetworkApi.login(user, secret);
                String[] codes = NetworkApi.networks(session, saved == null || !prefs.contains("code"));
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
        screen.message(message);
    }

    private void choose(String[] codes) {
        if (codes.length == 0) {
            prefs.edit().remove("code").putString("status", "此账号暂无可管理的组网，请联系管理员").apply();
        } else if (codes.length == 1) {
            select(codes[0]);
        } else {
            String[] names = codes.clone();
            for (int i = 0; i < codes.length; i++) names[i] = NetworkApi.networkName(codes[i]);
            new AlertDialog.Builder(this).setTitle("选择组网")
                    .setItems(names, (dialog, index) -> select(codes[index])).show();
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

    void toggle() {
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
