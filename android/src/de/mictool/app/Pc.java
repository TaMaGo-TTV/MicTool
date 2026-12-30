package de.mictool.app;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.os.Handler;
import android.os.Looper;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Verbindung zu MicTool am PC. Das Netz läuft auf einem eigenen Thread, alles andere hier nur auf dem Haupt-Thread.
 * Gefragt wird nur, solange jemand zuschaut: die offene App, die Kachel oder die Benachrichtigung bei hellem Bildschirm.
 */
final class Pc {
    /** Der PC kennt den Schlüssel nicht (mehr) */
    static final class Fremd extends IOException {}

    static final class Mikro {
        int id;
        String name;
        boolean stumm, weg;
    }

    static final class Sound {
        int id;
        String name;
        boolean an;
    }

    static final class Stand {
        boolean stumm;
        /** Fassung der App, die der PC anbietet */
        int app;
        final List<Mikro> mikros = new ArrayList<>();
        final List<Sound> sounds = new ArrayList<>();

        /** Nicht alle zusammen stumm, aber jedes für sich: auch dann hört dich niemand */
        boolean einzeln() {
            if (stumm || mikros.isEmpty()) return false;
            for (Mikro m : mikros) if (!m.stumm) return false;
            return true;
        }

        boolean still() {
            return stumm || einzeln();
        }

        String text() {
            return stumm ? "Stumm" : einzeln() ? "Einzeln stumm" : mikros.size() > 1 ? "Mikrofone an" : "Mikrofon an";
        }
    }

    enum Lage { WARTET, DA, WEG, FREMD }

    interface Antwort {
        /** fehler ist null, wenn es geklappt hat */
        void fertig(IOException fehler);
    }

    static Lage lage = Lage.WARTET;
    /** Letzter bekannter Stand, bleibt bei Verbindungsabbruch stehen */
    static Stand stand;

    private static final ExecutorService NETZ = Executors.newSingleThreadExecutor();
    private static final Handler HAUPT = new Handler(Looper.getMainLooper());
    private static final Map<Runnable, Integer> ZUSCHAUER = new HashMap<>();
    private static Context app;
    private static boolean fragt;
    private static int fehler;
    private static final Runnable TAKT = Pc::fragen;

    private Pc() {}

    static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("mictool", Context.MODE_PRIVATE);
    }

    static Adresse adresse(Context c) {
        return Adresse.lesen(prefs(c).getString("pc", null));
    }

    static void merken(Context c, Adresse a) {
        prefs(c).edit().putString("pc", a == null ? null : a.toString()).apply();
        lage = Lage.WARTET;
        stand = null;
        fehler = 0;
        melden();
    }

    /** Ab jetzt alle ms Millisekunden nachfragen und danach neu aufrufen */
    static void zuschauen(Context c, Runnable neu, int ms) {
        app = c.getApplicationContext();
        ZUSCHAUER.put(neu, ms);
        neu.run();
        fragen();
    }

    static void wegschauen(Runnable neu) {
        ZUSCHAUER.remove(neu);
        if (ZUSCHAUER.isEmpty()) HAUPT.removeCallbacks(TAKT);
    }

    private static void melden() {
        for (Runnable r : new ArrayList<>(ZUSCHAUER.keySet())) if (ZUSCHAUER.containsKey(r)) r.run();
    }

    private static void fragen() {
        HAUPT.removeCallbacks(TAKT);
        Adresse a = app == null ? null : adresse(app);
        if (fragt || a == null || ZUSCHAUER.isEmpty()) return;
        fragt = true;
        Context c = app;
        NETZ.execute(() -> holen(c, a));
    }

    /** Auf dem Netz-Thread */
    private static void holen(Context c, Adresse a) {
        Stand neu = null;
        IOException e = null;
        try {
            neu = lesen(rufen(c, a, "stand", "GET"));
        } catch (IOException x) {
            e = x;
        }
        Stand s = neu;
        IOException f = e;
        HAUPT.post(() -> uebernehmen(a, s, f));
    }

    private static void uebernehmen(Adresse a, Stand s, IOException f) {
        fragt = false;
        Adresse jetzt = app == null ? null : adresse(app);
        // Antwort eines PCs, von dem inzwischen auf einen anderen gewechselt wurde
        if (jetzt != null && jetzt.toString().equals(a.toString())) {
            if (f == null) {
                fehler = 0;
                stand = s;
                lage = Lage.DA;
            } else if (f instanceof Fremd) {
                fehler++;
                lage = Lage.FREMD;
            } else if (++fehler > 1 || lage != Lage.DA) {
                // Ein einzelner Aussetzer im WLAN ist noch kein Abbruch
                lage = Lage.WEG;
            }
            melden();
        }
        int ms = Integer.MAX_VALUE;
        for (int m : ZUSCHAUER.values()) ms = Math.min(ms, m);
        if (ms == Integer.MAX_VALUE) return;
        HAUPT.removeCallbacks(TAKT);
        // Ist der PC aus, seltener fragen: das schont den Akku
        HAUPT.postDelayed(TAKT, fehler > 5 ? ms * 5L : ms);
    }

    /** Befehl schicken und danach gleich den neuen Stand holen */
    static void senden(Context c, String pfad) {
        app = c.getApplicationContext();
        Adresse a = adresse(app);
        if (a == null) return;
        Context x = app;
        NETZ.execute(() -> {
            try {
                rufen(x, a, pfad, "POST");
            } catch (IOException e) {
                // Das zeigt gleich die Abfrage
            }
            holen(x, a);
        });
    }

    /** Alle stumm oder frei, je nachdem, was gerade gilt. Fragt erst nach, falls der Stand unbekannt ist. */
    static void umschalten(Context c) {
        app = c.getApplicationContext();
        if (lage == Lage.DA && stand != null) {
            senden(c, stand.stumm ? "stumm/aus" : "stumm/an");
            return;
        }
        Adresse a = adresse(app);
        if (a == null) return;
        Context x = app;
        NETZ.execute(() -> {
            try {
                boolean stumm = lesen(rufen(x, a, "stand", "GET")).stumm;
                rufen(x, a, stumm ? "stumm/aus" : "stumm/an", "POST");
            } catch (IOException e) {
                // Das zeigt gleich die Abfrage
            }
            holen(x, a);
        });
    }

    /** Vor dem ersten Verbinden: Ist da ein MicTool, das uns kennt? */
    static void pruefen(Context c, Adresse a, Antwort danach) {
        Context x = c.getApplicationContext();
        NETZ.execute(() -> {
            IOException f = null;
            try {
                lesen(rufen(x, a, "stand", "GET"));
            } catch (IOException e) {
                f = e;
            }
            IOException g = f;
            HAUPT.post(() -> danach.fertig(g));
        });
    }

    private static HttpURLConnection oeffnen(Context c, URL u) throws IOException {
        // Hat das WLAN gerade kein Internet, ginge es sonst über die mobilen Daten und fände den PC nicht
        ConnectivityManager m = c.getSystemService(ConnectivityManager.class);
        for (Network n : m.getAllNetworks()) {
            NetworkCapabilities k = m.getNetworkCapabilities(n);
            if (k != null && !k.hasTransport(NetworkCapabilities.TRANSPORT_VPN) && (k.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || k.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))) {
                return (HttpURLConnection) n.openConnection(u);
            }
        }
        return (HttpURLConnection) u.openConnection();
    }

    private static String rufen(Context c, Adresse a, String pfad, String art) throws IOException {
        HttpURLConnection h = oeffnen(c, new URL(a.url() + pfad));
        try {
            h.setConnectTimeout(2500);
            h.setReadTimeout(3000);
            h.setInstanceFollowRedirects(false);
            h.setUseCaches(false);
            h.setRequestMethod(art);
            int code = h.getResponseCode();
            if (code == 404) throw new Fremd();
            if (code == 204) return "";
            if (code != 200) throw new IOException("Antwort " + code);
            try (InputStream in = h.getInputStream()) {
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] b = new byte[8192];
                for (int n; (n = in.read(b)) > 0; ) {
                    out.write(b, 0, n);
                    if (out.size() > 1 << 20) throw new IOException("Antwort zu lang");
                }
                return out.toString("UTF-8");
            }
        } catch (RuntimeException e) {
            // Manche Geräte werfen bei gesperrtem Netz keine IOException
            throw new IOException(e);
        } finally {
            h.disconnect();
        }
    }

    private static Stand lesen(String t) throws IOException {
        try {
            JSONObject o = new JSONObject(t);
            Stand s = new Stand();
            s.stumm = o.getBoolean("stumm");
            s.app = o.optInt("app");
            JSONArray l = o.getJSONArray("mikros");
            for (int i = 0; i < l.length(); i++) {
                JSONObject x = l.getJSONObject(i);
                Mikro m = new Mikro();
                m.id = x.getInt("id");
                m.name = x.getString("name");
                m.stumm = x.getBoolean("stumm");
                m.weg = x.getBoolean("weg");
                s.mikros.add(m);
            }
            l = o.getJSONArray("sounds");
            for (int i = 0; i < l.length(); i++) {
                JSONObject x = l.getJSONObject(i);
                Sound k = new Sound();
                k.id = x.getInt("id");
                k.name = x.getString("name");
                k.an = x.getBoolean("an");
                s.sounds.add(k);
            }
            return s;
        } catch (JSONException e) {
            throw new IOException(e);
        }
    }
}
