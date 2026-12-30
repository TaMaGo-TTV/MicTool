package de.mictool.app;

import android.app.PendingIntent;
import android.content.Intent;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

/** Kachel in den Schnelleinstellungen: ein Tippen schaltet alle Mikros stumm oder frei. */
public final class Kachel extends TileService {
    private final Runnable neu = this::zeigen;

    @Override
    public void onCreate() {
        super.onCreate();
        Absturz.merken(this);
    }

    @Override
    public void onStartListening() {
        Pc.zuschauen(this, neu, 1500);
    }

    @Override
    public void onStopListening() {
        Pc.wegschauen(neu);
    }

    @Override
    public void onDestroy() {
        Pc.wegschauen(neu);
        super.onDestroy();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onClick() {
        if (Pc.adresse(this) != null && Pc.lage != Pc.Lage.FREMD) {
            Pc.umschalten(this);
            return;
        }
        Intent i = new Intent(this, Main.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 1, i, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
        } else {
            startActivityAndCollapse(i);
        }
    }

    private void zeigen() {
        Tile t = getQsTile();
        if (t == null) return;
        boolean da = Pc.lage == Pc.Lage.DA && Pc.stand != null, still = da && Pc.stand.still();
        String text = Pc.adresse(this) == null || Pc.lage == Pc.Lage.FREMD ? "PC verbinden" : da ? Pc.stand.text() : Pc.lage == Pc.Lage.WARTET ? "Verbinde …" : "Keine Verbindung";
        t.setState(da && !still ? Tile.STATE_ACTIVE : Tile.STATE_INACTIVE);
        t.setIcon(Icon.createWithResource(this, still ? R.drawable.ic_mic_off : R.drawable.ic_mic));
        if (Build.VERSION.SDK_INT >= 29) {
            t.setLabel("MicTool");
            t.setSubtitle(text);
        } else {
            t.setLabel(text);
        }
        t.setContentDescription("MicTool, " + text);
        t.updateTile();
    }
}
