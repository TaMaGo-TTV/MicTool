package de.mictool.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

/** Benachrichtigung mit Stummknopf, auch auf dem Sperrbildschirm. Fragt den PC nur, solange der Bildschirm an ist. */
public final class Dienst extends Service {
    private static final String KANAL = "stand", ENDE = "ende";
    private final Runnable neu = this::zeigen;
    private String gezeigt = "";
    private final BroadcastReceiver schirm = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            if (Intent.ACTION_SCREEN_ON.equals(i.getAction())) Pc.zuschauen(Dienst.this, neu, 2000);
            else Pc.wegschauen(neu);
        }
    };

    /** Startet oder beendet den Dienst, je nach Einstellung und Erlaubnis. Nur aus der offenen App heraus. */
    static void anpassen(Context c) {
        Intent i = new Intent(c, Dienst.class);
        boolean soll = Pc.adresse(c) != null && Pc.prefs(c).getBoolean("sperre", true) && c.getSystemService(NotificationManager.class).areNotificationsEnabled();
        if (!soll) {
            c.stopService(i);
            return;
        }
        try {
            c.startForegroundService(i);
        } catch (IllegalStateException e) {
            // App ist gerade doch nicht mehr offen, beim nächsten Öffnen klappt es
        }
    }

    @Override
    public void onCreate() {
        super.onCreate();
        Absturz.merken(this);
        // Normale Wichtigkeit ohne Ton: leise Benachrichtigungen blenden viele Handys auf dem Sperrbildschirm aus
        NotificationChannel k = new NotificationChannel(KANAL, "Mikrofon stummschalten", NotificationManager.IMPORTANCE_DEFAULT);
        k.setSound(null, null);
        k.enableVibration(false);
        k.setShowBadge(false);
        k.setLockscreenVisibility(Notification.VISIBILITY_PUBLIC);
        getSystemService(NotificationManager.class).createNotificationChannel(k);
        IntentFilter f = new IntentFilter(Intent.ACTION_SCREEN_ON);
        f.addAction(Intent.ACTION_SCREEN_OFF);
        registerReceiver(schirm, f);
    }

    @Override
    public int onStartCommand(Intent i, int flags, int id) {
        // Muss nach jedem Start sofort kommen, auch wenn es gleich wieder endet
        Notification n = bauen();
        try {
            if (Build.VERSION.SDK_INT >= 29) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
            else startForeground(1, n);
        } catch (IllegalStateException e) {
            // Android hat den Dienst im Hintergrund neu gestartet, erlaubt ihn dort aber nicht. Beim nächsten Öffnen läuft er wieder.
            stopSelf();
            return START_NOT_STICKY;
        }
        String was = i == null ? null : i.getAction();
        if (ENDE.equals(was) || Pc.adresse(this) == null) {
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelf();
            return START_NOT_STICKY;
        }
        if (was != null) Pc.senden(this, was);
        if (getSystemService(PowerManager.class).isInteractive()) Pc.zuschauen(this, neu, 2000);
        return START_STICKY;
    }

    @Override
    public void onDestroy() {
        Pc.wegschauen(neu);
        unregisterReceiver(schirm);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }

    private void zeigen() {
        String jetzt = Pc.lage + (Pc.stand == null ? "" : Pc.stand.text());
        if (jetzt.equals(gezeigt)) return;
        getSystemService(NotificationManager.class).notify(1, bauen());
    }

    private PendingIntent tun(String was) {
        // Der Befehl steckt in der Aktion, dadurch bleiben die Knöpfe auseinander
        return PendingIntent.getForegroundService(this, 0, new Intent(this, Dienst.class).setAction(was), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private Notification bauen() {
        gezeigt = Pc.lage + (Pc.stand == null ? "" : Pc.stand.text());
        boolean da = Pc.lage == Pc.Lage.DA && Pc.stand != null, still = da && Pc.stand.still();
        String text = da ? Pc.stand.text() : Pc.lage == Pc.Lage.WARTET ? "Verbinde …" : Pc.lage == Pc.Lage.FREMD ? "Code am PC neu scannen" : "Keine Verbindung zum PC";
        Notification.Builder b = new Notification.Builder(this, KANAL)
            .setSmallIcon(still ? R.drawable.ic_mic_off : R.drawable.ic_mic)
            .setColor(still ? 0xffd51a2a : 0xffd68600)
            .setContentTitle(text)
            .setContentText("MicTool")
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setCategory(Notification.CATEGORY_SERVICE)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setContentIntent(PendingIntent.getActivity(this, 0, new Intent(this, Main.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE))
            .setDeleteIntent(tun(ENDE));
        if (Build.VERSION.SDK_INT >= 31) b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        if (da) {
            boolean stumm = Pc.stand.stumm;
            b.addAction(knopf(stumm ? R.drawable.ic_mic : R.drawable.ic_mic_off, stumm ? "Freigeben" : "Stummschalten", stumm ? "stumm/aus" : "stumm/an"));
            if (!Pc.stand.sounds.isEmpty()) b.addAction(knopf(R.drawable.ic_stop, "Sounds stoppen", "stopp"));
        }
        return b.build();
    }

    private Notification.Action knopf(int bild, String text, String was) {
        return new Notification.Action.Builder(Icon.createWithResource(this, bild), text, tun(was)).build();
    }
}
