package io.github.kongdd.easytier;

import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.VpnService;
import android.os.Binder;
import android.os.IBinder;
import android.os.ParcelFileDescriptor;

// Android unbinds this service when the TUN disappears. Keep the sticky
// foreground service separate so that unbinding cannot cancel its restart.
public final class VpnEndpoint extends VpnService {
    final class LocalBinder extends Binder {
        VpnEndpoint endpoint() {
            return VpnEndpoint.this;
        }
    }

    @Override public IBinder onBind(Intent intent) {
        return SERVICE_INTERFACE.equals(intent.getAction()) ? super.onBind(intent) : new LocalBinder();
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        // Android's always-on VPN entry point, including after reboot.
        if (getSharedPreferences("vpn", MODE_PRIVATE).getBoolean("resume", false)) {
            startForegroundService(new Intent(this, TunnelService.class));
        }
        stopSelf(startId);
        return START_NOT_STICKY;
    }

    @Override public void onRevoke() {
        TunnelService.revoke();
    }

    ParcelFileDescriptor establish(NetworkState state) throws PackageManager.NameNotFoundException {
        return new Builder().setSession("EasyTier UI").setMtu(1300)
                .addAddress(state.ip, state.prefix).addRoute(state.subnet, state.prefix)
                .addDisallowedApplication(getPackageName()).establish();
    }
}
