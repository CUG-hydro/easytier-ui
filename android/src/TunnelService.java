package io.github.kongdd.easytier;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.ComponentName;
import android.content.Intent;
import android.content.ServiceConnection;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.VpnService;
import android.os.IBinder;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.util.Log;

import com.easytier.jni.EasyTierJNI;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;
import org.json.JSONException;
import org.json.JSONObject;

public final class TunnelService extends Service implements ServiceConnection {
    static final String CONNECT = "connect";
    static final String DISCONNECT = "disconnect";
    private static final String CHANNEL = "vpn";
    // The JNI runtime is process-wide. Serialize teardown and a subsequent start.
    private static final ScheduledExecutorService worker = Executors.newSingleThreadScheduledExecutor();
    private static volatile TunnelService current;
    private SharedPreferences prefs;
    private VpnEndpoint vpn;
    private boolean bound;
    private ParcelFileDescriptor tun;
    private volatile String address;
    private volatile long connectedAt;
    private boolean firstSample = true;
    private int retrySeconds = 2;
    private boolean started;
    private String session, code;
    private long verifiedAt;

    static boolean isActive() {
        return current != null;
    }

    static String localAddress() {
        TunnelService service = current;
        return service == null ? null : service.address;
    }

    static long connectedAt() {
        TunnelService service = current;
        return service == null ? 0 : service.connectedAt;
    }

    // Visible dashboard only. A missing measurement must never restart a working VPN.
    static ScheduledFuture<?> watch(Consumer<JSONObject> listener) {
        return worker.scheduleWithFixedDelay(() -> {
            TunnelService service = current;
            if (service == null || service.address == null) return;
            try {
                String raw = EasyTierJNI.collectNetworkInfos(1);
                JSONObject sample = new JSONObject(NetworkApi.peers(raw, service.firstSample));
                service.firstSample = false;
                if (current == service) listener.accept(sample);
            } catch (IOException | JSONException | RuntimeException error) {
                service.firstSample = true;
                if (current == service) listener.accept(null);
            }
        }, 0, 2, TimeUnit.SECONDS);
    }

    @Override public void onCreate() {
        super.onCreate();
        prefs = getSharedPreferences("vpn", MODE_PRIVATE);
        getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel(CHANNEL, "后台组网", NotificationManager.IMPORTANCE_LOW));
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if (DISCONNECT.equals(action)) {
            disconnect("点击右侧开关重新连接");
            return START_NOT_STICKY;
        }
        if (current == this) return START_STICKY;
        session = prefs.getString("session", null);
        code = prefs.getString("code", null);
        boolean resume = prefs.getBoolean("resume", false);
        if (session == null || code == null || (!CONNECT.equals(action) && !resume)) {
            stopSelf();
            return START_NOT_STICKY;
        }
        startForeground(1, notification("正在启动组网"));
        current = this;
        prefs.edit().putBoolean("resume", true).putString("status", "正在启动组网").apply();
        bound = bindService(new Intent(this, VpnEndpoint.class), this, BIND_AUTO_CREATE);
        if (!bound) {
            disconnect("无法启动 VPN 服务");
            return START_NOT_STICKY;
        }
        return START_STICKY;
    }

    @Override public IBinder onBind(Intent intent) {
        return null;
    }

    @Override public void onServiceConnected(ComponentName name, IBinder binder) {
        vpn = ((VpnEndpoint.LocalBinder) binder).endpoint();
        worker.execute(this::refresh);
    }

    @Override public void onServiceDisconnected(ComponentName name) {
        disconnect("VPN 服务已停止");
    }

    private void refresh() {
        if (current != this) return;
        if (VpnService.prepare(this) != null) {
            disconnect("请重新授权 VPN");
            return;
        }
        int delay;
        try {
            if (!started) {
                String profile = NetworkApi.profile(session, code);
                if (current != this) return;
                verifiedAt = SystemClock.elapsedRealtime();
                check(EasyTierJNI.runNetworkInstance(profile));
                started = true;
                // The core returns before the instance leaves its Created state.
                worker.schedule(this::refresh, 1, TimeUnit.SECONDS);
                return;
            }
            verifyAccess();
            if (current != this) return;
            NetworkState state = NetworkState.read(EasyTierJNI.collectNetworkInfos(1));
            if (state == null) {
                update("正在获取虚拟 IPv4");
                delay = 3;
            } else {
                String next = state.ip + "/" + state.prefix;
                if (!next.equals(address)) attach(state, next);
                update(state.ip + (state.hasPeer ? " · 已发现远端路由" : " · 等待对端"));
                retrySeconds = 2;
                delay = 15;
            }
        } catch (FileNotFoundException | SecurityException error) {
            if (current == this && session.equals(prefs.getString("session", null))) {
                SharedPreferences.Editor editor = prefs.edit();
                if (error instanceof FileNotFoundException) editor.remove("code");
                else editor.clear();
                editor.apply();
                disconnect(error.getMessage());
            }
            return;
        } catch (Exception error) {
            // JNI errors may contain the network secret. Never log their messages.
            Log.w(CHANNEL, "Tunnel unavailable: " + error.getClass().getSimpleName());
            release();
            delay = retrySeconds;
            retrySeconds = Math.min(60, retrySeconds * 2);
            update("组网未就绪，" + delay + " 秒后重试");
        }
        if (current == this) worker.schedule(this::refresh, delay, TimeUnit.SECONDS);
    }

    private void verifyAccess() throws IOException {
        long age = SystemClock.elapsedRealtime() - verifiedAt;
        if (age < 60_000) return;
        try {
            NetworkApi.check(session, code);
            verifiedAt = SystemClock.elapsedRealtime();
        } catch (FileNotFoundException closed) {
            throw closed;
        } catch (IOException offline) {
            // Keep the tunnel during brief network changes, never on explicit revocation.
            if (age >= 180_000) throw offline;
        }
    }

    private void attach(NetworkState state, String next)
            throws IOException, PackageManager.NameNotFoundException {
        ParcelFileDescriptor device = vpn.establish(state);
        if (device == null) throw new IOException("VPN permission lost");
        // EasyTier borrows the fd (close_fd_on_drop=false); Android retains ownership.
        ParcelFileDescriptor previous = tun;
        tun = device;
        try {
            check(EasyTierJNI.setTunFd(state.instance, device.getFd()));
            connectedAt = SystemClock.elapsedRealtime();
            address = next;
            firstSample = true;
        } finally {
            if (previous != null) previous.close();
        }
    }

    private static void check(int result) throws IOException {
        if (result != 0) throw new IOException("EasyTier operation failed");
    }

    private void release() {
        try (ParcelFileDescriptor device = tun) {
            if (started) check(EasyTierJNI.retainNetworkInstance(new String[0]));
            started = false;
        } catch (Exception error) {
            Log.w(CHANNEL, "Could not release tunnel cleanly");
        }
        tun = null;
        address = null;
    }

    private synchronized void update(String status) {
        if (current != this || status.equals(prefs.getString("status", ""))) return;
        prefs.edit().putString("status", status).apply();
        getSystemService(NotificationManager.class).notify(1, notification(status));
    }

    private Notification notification(String status) {
        int flags = PendingIntent.FLAG_IMMUTABLE;
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), flags);
        Intent stop = new Intent(this, TunnelService.class).setAction(DISCONNECT);
        PendingIntent disconnect = PendingIntent.getService(this, 0, stop, flags);
        return new Notification.Builder(this, CHANNEL).setSmallIcon(android.R.drawable.ic_menu_manage)
                .setContentTitle("EasyTier UI").setContentText(status).setContentIntent(open)
                .setOngoing(true).setOnlyAlertOnce(true)
                .addAction(new Notification.Action.Builder(null, "断开", disconnect).build())
                .build();
    }

    private synchronized void disconnect(String message) {
        current = null;
        prefs.edit().putBoolean("resume", false).putString("status", message).apply();
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    static void revoke() {
        TunnelService service = current;
        if (service != null) service.disconnect("VPN 授权已撤销");
    }

    @Override public void onDestroy() {
        if (current == this) current = null;
        if (bound) unbindService(this);
        worker.execute(this::release);
        super.onDestroy();
    }
}
