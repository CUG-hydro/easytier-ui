package io.github.kongdd.easytier;

import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.text.InputType;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.widget.BaseAdapter;
import android.widget.Chronometer;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.ScrollView;
import android.widget.TextView;
import org.json.JSONArray;
import org.json.JSONObject;

import static android.view.ViewGroup.LayoutParams.MATCH_PARENT;
import static android.view.ViewGroup.LayoutParams.WRAP_CONTENT;

final class Dashboard extends BaseAdapter {
    static final int PAPER = 0xfff3f6fb;
    private static final int INK = 0xff142743, MUTED = 0xff60718a, WHITE = 0xffffffff;
    private static final int TEAL = 0xff007969, MINT = 0xff79f1d0, BLUE = 0xff8bcaff;
    private final MainActivity app;
    private final ListView devices;
    private final ScrollView login;
    private TextView title, detail, upload, download, count, summary, network, empty, submit, error;
    private ImageView power;
    private Chronometer duration;
    private LinearLayout selector;
    private JSONArray peers;
    EditText username, password;

    Dashboard(MainActivity app) {
        this.app = app;
        FrameLayout root = new FrameLayout(app);
        root.setFitsSystemWindows(true);
        root.setBackgroundColor(PAPER);
        login = new ScrollView(app);
        login.addView(loginForm());
        devices = new ListView(app);
        devices.setDivider(null);
        devices.setSelector(android.R.color.transparent);
        devices.addHeaderView(header(), null, false);
        devices.setAdapter(this);
        root.addView(login);
        root.addView(devices);
        app.setContentView(root);
    }

    private int dp(int value) {
        return Math.round(value * app.getResources().getDisplayMetrics().density);
    }

    private LinearLayout box(boolean horizontal, int x, int y) {
        LinearLayout layout = new LinearLayout(app);
        layout.setOrientation(horizontal ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        if (horizontal) layout.setGravity(Gravity.CENTER_VERTICAL);
        layout.setPadding(dp(x), dp(y), dp(x), dp(y));
        return layout;
    }

    private GradientDrawable shape(int color, int radius) {
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(color);
        bg.setCornerRadius(dp(radius));
        return bg;
    }

    private Drawable button(int color, int radius) {
        return new RippleDrawable(ColorStateList.valueOf(0x260f8e89), shape(color, radius), null);
    }

    private TextView label(LinearLayout parent, String text, int size, int color, boolean bold) {
        TextView view = new TextView(app);
        view.setText(text);
        view.setTextSize(size);
        view.setTextColor(color);
        if (bold) view.setTypeface(Typeface.DEFAULT_BOLD);
        parent.addView(view);
        return view;
    }

    private void grow(View view) {
        view.setLayoutParams(new LinearLayout.LayoutParams(0, WRAP_CONTENT, 1));
    }

    private void gap(LinearLayout parent, int height) {
        parent.addView(new View(app), MATCH_PARENT, dp(height));
    }

    private Drawable icon(int id, int color) {
        Drawable drawable = app.getDrawable(id).mutate();
        drawable.setTint(color);
        return drawable;
    }

    private LinearLayout brand(boolean settings) {
        LinearLayout row = box(true, 0, 0);
        ImageView mark = new ImageView(app);
        mark.setImageResource(R.drawable.icon);
        row.addView(mark, dp(40), dp(40));
        TextView name = label(row, "EasyTier", 22, INK, true);
        name.setPadding(dp(8), 0, 0, 0);
        grow(name);
        if (settings) {
            ImageView gear = new ImageView(app);
            gear.setContentDescription("账号与设置");
            gear.setImageDrawable(icon(R.drawable.settings, INK));
            gear.setScaleType(ImageView.ScaleType.CENTER);
            gear.setBackground(button(WHITE, 24));
            gear.setOnClickListener(v -> app.settings());
            row.addView(gear, dp(46), dp(46));
        }
        return row;
    }

    private EditText field(LinearLayout form, String hint, int symbol, int variation) {
        EditText input = new EditText(app);
        input.setHint(hint);
        input.setSingleLine(true);
        input.setInputType(InputType.TYPE_CLASS_TEXT | variation);
        input.setTextSize(16);
        input.setTextColor(INK);
        input.setHintTextColor(MUTED);
        input.setCompoundDrawablesWithIntrinsicBounds(icon(symbol, MUTED), null, null, null);
        input.setCompoundDrawablePadding(dp(12));
        input.setBackground(shape(WHITE, 15));
        input.setPadding(dp(16), dp(16), dp(16), dp(16));
        form.addView(input);
        return input;
    }

    private LinearLayout loginForm() {
        LinearLayout form = box(false, 24, 28);
        form.addView(brand(false));
        gap(form, 60);
        label(form, "登录组网", 31, INK, true);
        gap(form, 8);
        label(form, "使用服务端账号，自动获取你的组网", 15, MUTED, false);
        gap(form, 32);
        username = field(form, "用户名（工号）", R.drawable.user, InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        gap(form, 14);
        password = field(form, "密码", R.drawable.lock, InputType.TYPE_TEXT_VARIATION_PASSWORD);
        password.setImeOptions(EditorInfo.IME_ACTION_DONE);
        password.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_DONE) return false;
            app.loadNetworks();
            return true;
        });
        gap(form, 24);
        submit = label(form, "登录", 17, WHITE, true);
        submit.setGravity(Gravity.CENTER);
        submit.setMinHeight(dp(54));
        submit.setBackground(button(TEAL, 16));
        submit.setOnClickListener(v -> app.loadNetworks());
        gap(form, 12);
        error = label(form, "", 14, 0xffae3333, false);
        error.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        return form;
    }

    private TextView metric(LinearLayout row, String text, int color) {
        LinearLayout column = box(false, 0, 0);
        row.addView(column);
        grow(column);
        label(column, text, 13, color, true);
        gap(column, 3);
        return label(column, "—", 20, WHITE, true);
    }

    private LinearLayout connectionCard() {
        LinearLayout card = box(false, 20, 20);
        GradientDrawable navy = shape(INK, 24);
        navy.setOrientation(GradientDrawable.Orientation.TL_BR);
        navy.setColors(new int[]{0xff142747, 0xff19415a});
        card.setBackground(navy);
        LinearLayout top = box(true, 0, 0);
        LinearLayout state = box(false, 0, 0);
        top.addView(state);
        grow(state);
        title = label(state, "", 24, WHITE, true);
        gap(state, 4);
        detail = label(state, "", 13, 0xffc2d4e7, false);
        power = new ImageView(app);
        power.setImageResource(R.drawable.power);
        power.setPadding(dp(14), dp(14), dp(14), dp(14));
        power.setOnClickListener(v -> app.toggle());
        top.addView(power, dp(58), dp(58));
        card.addView(top);
        gap(card, 20);
        View rule = new View(app);
        rule.setBackgroundColor(0x26ffffff);
        card.addView(rule, MATCH_PARENT, dp(1));
        gap(card, 15);
        LinearLayout rates = box(true, 0, 0);
        upload = metric(rates, "↑  上传", MINT);
        download = metric(rates, "↓  下载", BLUE);
        card.addView(rates);
        return card;
    }

    private LinearLayout header() {
        LinearLayout header = box(false, 18, 0);
        gap(header, 16);
        header.addView(brand(true));
        gap(header, 19);
        header.addView(connectionCard());
        gap(header, 12);
        selector = box(true, 16, 0);
        selector.setMinimumHeight(dp(50));
        selector.setBackground(button(WHITE, 15));
        network = label(selector, "", 14, INK, false);
        grow(network);
        network.setCompoundDrawablesWithIntrinsicBounds(icon(R.drawable.network, TEAL), null, null, null);
        network.setCompoundDrawablePadding(dp(10));
        duration = new Chronometer(app);
        duration.setTextColor(MUTED);
        duration.setTextSize(13);
        duration.setFormat("时长  %s");
        selector.addView(duration);
        selector.setOnClickListener(v -> app.loadNetworks());
        header.addView(selector);
        gap(header, 24);
        LinearLayout devices = box(true, 2, 0);
        count = label(devices, "", 18, INK, true);
        grow(count);
        summary = label(devices, "", 13, TEAL, true);
        header.addView(devices);
        gap(header, 12);
        empty = label(header, "", 14, MUTED, false);
        empty.setPadding(dp(16), dp(32), dp(16), dp(32));
        empty.setGravity(Gravity.CENTER);
        empty.setBackground(shape(WHITE, 18));
        return header;
    }

    void message(String text) {
        if (login.getVisibility() == View.VISIBLE) error.setText(text);
        else detail.setText(text);
    }

    void render(boolean signedIn, boolean busy, String code, String status) {
        login.setVisibility(signedIn ? View.GONE : View.VISIBLE);
        devices.setVisibility(signedIn ? View.VISIBLE : View.GONE);
        username.setEnabled(!busy);
        password.setEnabled(!busy);
        submit.setEnabled(!busy);
        submit.setText(busy ? "登录中…" : "登录");
        if (!signedIn) {
            duration.stop();
            error.setText(status);
            sample(null);
            return;
        }
        boolean active = TunnelService.isActive();
        String ip = TunnelService.localAddress();
        boolean connected = ip != null;
        title.setText(connected ? "已连接" : active ? "连接中" : "未连接");
        detail.setText(connected ? "本机 IP   " + ip : status);
        power.setContentDescription(active ? "断开" : "连接");
        power.setBackground(button(connected ? MINT : WHITE, 30));
        power.setEnabled(!busy && !code.isEmpty());
        power.setAlpha(power.isEnabled() ? 1f : 0.5f);
        selector.setEnabled(!busy && !active);
        String group = code.isEmpty() ? "选择组网" : NetworkApi.networkName(code);
        if (code.length() == 32) group = "组网   " + code.substring(0, 8);
        network.setText(active ? group : group + "   ›");
        duration.setVisibility(connected ? View.VISIBLE : View.GONE);
        if (connected) {
            duration.setBase(TunnelService.connectedAt());
            duration.start();
        } else {
            duration.stop();
            sample(null);
        }
    }

    void sample(JSONObject data) {
        peers = data == null ? null : data.optJSONArray("peers");
        upload.setText(data == null ? "—" : data.optString("up"));
        download.setText(data == null ? "—" : data.optString("down"));
        count.setText("对端设备  " + getCount());
        summary.setText(data == null ? "" : "P2P  " + data.optInt("direct") + "    中继  " + data.optInt("relay"));
        empty.setVisibility(getCount() == 0 ? View.VISIBLE : View.GONE);
        empty.setText(!TunnelService.isActive() ? "连接组网后，在这里查看设备" :
                data == null ? "正在获取设备状态…" : "暂无可达的对端设备");
        notifyDataSetChanged();
    }

    @Override public int getCount() { return peers == null ? 0 : peers.length(); }
    @Override public JSONObject getItem(int index) { return peers.optJSONObject(index); }
    @Override public long getItemId(int index) { return index; }
    @Override public boolean isEnabled(int position) { return false; }

    @Override public View getView(int index, View recycled, ViewGroup parent) {
        DeviceRow row = recycled == null ? new DeviceRow() : (DeviceRow) recycled;
        row.bind(getItem(index));
        return row;
    }

    private final class DeviceRow extends LinearLayout {
        final TextView name, badge, latency, ip, rates, remote;

        DeviceRow() {
            super(app);
            setPadding(dp(18), 0, dp(18), dp(10));
            LinearLayout card = box(false, 15, 14);
            card.setBackground(shape(WHITE, 16));
            addView(card, MATCH_PARENT, WRAP_CONTENT);
            LinearLayout top = box(true, 0, 0);
            name = label(top, "", 16, INK, true);
            name.setSingleLine();
            name.setEllipsize(TextUtils.TruncateAt.END);
            grow(name);
            badge = label(top, "", 12, TEAL, true);
            badge.setPadding(dp(8), dp(3), dp(8), dp(3));
            latency = label(top, "", 13, MUTED, false);
            latency.setPadding(dp(8), 0, 0, 0);
            card.addView(top);
            gap(card, 8);
            LinearLayout bottom = box(true, 0, 0);
            LinearLayout info = box(false, 0, 0);
            bottom.addView(info);
            grow(info);
            ip = label(info, "", 13, MUTED, false);
            gap(info, 3);
            rates = label(info, "", 12, MUTED, false);
            remote = label(bottom, "远程", 14, TEAL, true);
            remote.setGravity(Gravity.CENTER);
            remote.setMinHeight(dp(46));
            remote.setPadding(dp(14), 0, dp(14), 0);
            remote.setCompoundDrawablesWithIntrinsicBounds(icon(R.drawable.desktop, TEAL), null, null, null);
            remote.setCompoundDrawablePadding(dp(6));
            remote.setBackground(button(0xffe1f7f3, 12));
            card.addView(bottom);
        }

        void bind(JSONObject peer) {
            boolean direct = peer.optBoolean("direct");
            String host = peer.optString("name");
            name.setText(host.isEmpty() ? "未命名设备" : host);
            badge.setText(direct ? "P2P 直连" : "中继");
            badge.setTextColor(direct ? TEAL : 0xff975000);
            badge.setBackground(shape(direct ? 0xffd9f8ed : 0xffffefd7, 7));
            latency.setText(peer.optString("latency"));
            String address = peer.optString("ip");
            ip.setText(address.isEmpty() ? "无虚拟 IP" : address);
            remote.setVisibility(peer.optBoolean("remote") ? View.VISIBLE : View.GONE);
            remote.setContentDescription("用 RustDesk 远程连接 " + address);
            remote.setOnClickListener(v -> app.remote(address));
            rates.setText("↑ " + peer.optString("up") + "    ↓ " + peer.optString("down"));
        }
    }
}
