package de.mictool.app;

import android.content.Context;
import java.io.File;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;

/** Hebt den letzten Absturzbericht nur auf dem Handy auf, damit die App ihn beim nächsten Start zeigen kann. */
final class Absturz {
    private static boolean an;

    private Absturz() {}

    private static File datei(Context c) {
        return new File(c.getFilesDir(), "absturz.txt");
    }

    static void merken(Context c) {
        if (an) return;
        an = true;
        Context x = c.getApplicationContext();
        Thread.UncaughtExceptionHandler alt = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            try (PrintWriter w = new PrintWriter(datei(x), "UTF-8")) {
                w.println("Android " + android.os.Build.VERSION.SDK_INT + ", " + android.os.Build.MANUFACTURER + " " + android.os.Build.MODEL);
                e.printStackTrace(w);
            } catch (Exception egal) {
                // Dann eben ohne Bericht
            }
            if (alt != null) alt.uncaughtException(t, e);
        });
    }

    /** Liefert den Bericht einmal, danach ist er weg */
    static String holen(Context c) {
        File f = datei(c);
        if (!f.exists()) return null;
        try {
            return new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8);
        } catch (Exception e) {
            return null;
        } finally {
            f.delete();
        }
    }
}
