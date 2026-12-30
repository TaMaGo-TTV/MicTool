package de.mictool.app;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.NotificationManager;
import android.app.StatusBarManager;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ComponentName;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.Icon;
import android.graphics.drawable.RippleDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.text.InputType;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.io.IOException;
import java.util.List;

/** Verbinden, großer Stummknopf, Sounds und Einstellungen. Farben und Maße wie das MicTool-Fenster am PC. */
public final class Main extends Activity {
    private static final int GRUND = 0xff0e0e10, FLAECHE = 0xff141417, KARTE = 0xff1b1b1f, KNOPF = 0xff232328, RAND = 0xff3a3a42;
    private static final int TEXT = 0xffececef, MATT = 0xffa2a2ac, DUNKEL = 0xff131316, GOLD = 0xfff0b525, GRUEN = 0xff69cfa0;
    private static final int ROT = 0xfff08a8a, ROTGRUND = 0xff5a2226, ROTRAND = 0xff8f3a40, ROTTEXT = 0xffffd9d9, TON = 0xff3d2a0a;
    private static final int VOLL = ViewGroup.LayoutParams.MATCH_PARENT, INHALT = ViewGroup.LayoutParams.WRAP_CONTENT;

    private final Runnable neu = this::zeigen;
    private FrameLayout wurzel;
    /** Aus einem Link oder von Hand, aber noch nicht bestätigt */
    private Adresse angebot;
    private int seite;
    private boolean offen;

    // Hauptansicht, alle null, solange die Verbinden-Seite zu sehen ist
    private ImageView logo, rundBild;
    private TextView lage, rundText, rundHinweis;
    private LinearLayout rund, mikros, sounds, einstellungen;
    private View[] seiten;
    private LinearLayout[] reiter;
    private String optionen = "";

    // ------------------------------------------------------------ Ablauf

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Absturz.merken(this);
        wurzel = new FrameLayout(this);
        wurzel.setBackgroundColor(GRUND);
        wurzel.setOnApplyWindowInsetsListener((v, i) -> {
            raender(v, i);
            return i;
        });
        setContentView(wurzel);
        if (b != null) seite = b.getInt("seite");
        annehmen(getIntent());
        aufbauen();
        String bericht = Absturz.holen(this);
        if (bericht != null) {
            new AlertDialog.Builder(this)
                .setTitle("MicTool ist beim letzten Mal abgestürzt")
                .setMessage(bericht.length() > 1500 ? bericht.substring(0, 1500) : bericht)
                .setPositiveButton("Bericht kopieren", (d, w) -> getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("MicTool", bericht)))
                .setNegativeButton("Schließen", null)
                .show();
        }
    }

    @SuppressWarnings("deprecation")
    private static void raender(View v, WindowInsets i) {
        if (Build.VERSION.SDK_INT >= 30) {
            Insets r = i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            v.setPadding(r.left, r.top, r.right, r.bottom);
        } else {
            v.setPadding(i.getSystemWindowInsetLeft(), i.getSystemWindowInsetTop(), i.getSystemWindowInsetRight(), i.getSystemWindowInsetBottom());
        }
    }

    @Override
    protected void onSaveInstanceState(Bundle b) {
        super.onSaveInstanceState(b);
        b.putInt("seite", seite);
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        annehmen(i);
        aufbauen();
    }

    /** Link von der Handy-Webseite. Jede Seite könnte so einen Link setzen, deshalb wird ein neuer PC erst nach einem Tippen übernommen. */
    private void annehmen(Intent i) {
        Uri u = i == null ? null : i.getData();
        if (u == null) return;
        setIntent(new Intent());
        Adresse a = Adresse.lesen(u.toString()), alt = Pc.adresse(this);
        angebot = a == null || (alt != null && alt.toString().equals(a.toString())) ? null : a;
    }

    @Override
    protected void onStart() {
        super.onStart();
        offen = true;
        Pc.zuschauen(this, neu, 1000);
        Dienst.anpassen(this);
    }

    @Override
    protected void onStop() {
        offen = false;
        Pc.wegschauen(neu);
        super.onStop();
    }

    /** Gedreht, gefaltet oder geteilter Bildschirm: neu anordnen. Die Verbinden-Seite passt immer und behält so ihre Eingabe. */
    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        if (rund != null) aufbauen();
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent e) {
        if (!lautstaerke(code)) return super.onKeyDown(code, e);
        if (e.getRepeatCount() == 0) schalten(wurzel);
        return true;
    }

    @Override
    public boolean onKeyUp(int code, KeyEvent e) {
        return lautstaerke(code) || super.onKeyUp(code, e);
    }

    private boolean lautstaerke(int code) {
        return (code == KeyEvent.KEYCODE_VOLUME_DOWN || code == KeyEvent.KEYCODE_VOLUME_UP) && rund != null && an("taste", false);
    }

    private boolean an(String name, boolean sonst) {
        return Pc.prefs(this).getBoolean(name, sonst);
    }

    private void spueren(View v) {
        if (an("vibrieren", true)) v.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY);
    }

    private void schalten(View v) {
        spueren(v);
        Pc.umschalten(this);
    }

    private void aufbauen() {
        rund = null;
        wurzel.removeAllViews();
        if (angebot != null || Pc.adresse(this) == null) wurzel.addView(verbinden());
        else wurzel.addView(haupt());
        wurzel.requestApplyInsets();
        wach();
        zeigen();
    }

    private void wach() {
        if (rund != null && an("wach", false)) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    // ------------------------------------------------------------ Verbinden

    private View verbinden() {
        LinearLayout s = spalte(24);
        s.setPadding(rand(), dp(16), rand(), dp(24));
        LinearLayout kopf = zeile(12);
        kopf.addView(bild(R.drawable.logo, 36, 0));
        kopf.addView(text("PC verbinden", 18, TEXT, true));
        s.addView(kopf);

        TextView meldung = text("", 14, ROT, false);
        meldung.setVisibility(View.GONE);
        if (angebot != null) {
            Adresse a = angebot;
            LinearLayout k = karte();
            LinearLayout t = spalte(0);
            t.addView(text("Dein PC", 16, TEXT, true));
            t.addView(text(a.ip, 14, MATT, false));
            k.addView(t, new LinearLayout.LayoutParams(0, INHALT, 1));
            TextView b = knopf("Verbinden", TEXT, DUNKEL);
            b.setOnClickListener(v -> versuchen(a, b, meldung));
            k.addView(b);
            s.addView(k);
        } else {
            LinearLayout w = spalte(12);
            String[] schritte = {"Öffne MicTool am PC und dort die Fernbedienung", "Scanne den Code mit der Kamera deines Handys und öffne den Link", "Tippe auf der Seite auf „App nutzen“ und dann auf „Mit der App verbinden“"};
            for (int i = 0; i < schritte.length; i++) {
                LinearLayout z = zeile(12);
                z.setGravity(Gravity.TOP);
                z.addView(text((i + 1) + ".", 16, GOLD, true));
                z.addView(text(schritte[i], 16, TEXT, false), new LinearLayout.LayoutParams(0, INHALT, 1));
                w.addView(z);
            }
            s.addView(w);
        }

        LinearLayout h = spalte(8);
        h.addView(text("Oder die Adresse der Seite einfügen", 14, MATT, false));
        EditText e = new EditText(this);
        e.setSingleLine(true);
        e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        e.setHint("http://192.168.…");
        e.setTextColor(TEXT);
        e.setHintTextColor(MATT);
        e.setTextSize(16);
        e.setPadding(dp(16), 0, dp(16), 0);
        e.setBackground(form(KNOPF, 0, 8));
        e.setMinHeight(dp(48));
        h.addView(e, new LinearLayout.LayoutParams(VOLL, INHALT));
        TextView ok = knopf("Mit dieser Adresse verbinden", KNOPF, TEXT);
        ok.setOnClickListener(v -> {
            Adresse a = Adresse.lesen(e.getText().toString());
            if (a == null) melden(meldung, "Das ist keine Adresse von MicTool. Sie beginnt mit http://192.168 oder http://10.");
            else versuchen(a, ok, meldung);
        });
        h.addView(ok, new LinearLayout.LayoutParams(VOLL, INHALT));
        s.addView(meldung);
        s.addView(h);

        if (Pc.adresse(this) != null) {
            TextView z = knopf("Beim bisherigen PC bleiben", GRUND, MATT);
            z.setOnClickListener(v -> {
                angebot = null;
                aufbauen();
            });
            s.addView(z, new LinearLayout.LayoutParams(VOLL, INHALT));
        }
        return rollen(s);
    }

    private static void melden(TextView m, String t) {
        m.setText(t);
        m.setVisibility(View.VISIBLE);
    }

    private void versuchen(Adresse a, TextView knopf, TextView meldung) {
        CharSequence alt = knopf.getText();
        knopf.setEnabled(false);
        knopf.setText("Verbinde …");
        meldung.setVisibility(View.GONE);
        Pc.pruefen(this, a, f -> {
            if (isDestroyed()) return;
            if (f != null) {
                knopf.setEnabled(true);
                knopf.setText(alt);
                melden(meldung, f instanceof Pc.Fremd ? "Dieser Code gilt nicht mehr. Scanne den Code am PC neu." : "Der PC antwortet nicht. Ist MicTool offen, und ist das Handy im selben WLAN?");
                return;
            }
            angebot = null;
            Pc.merken(this, a);
            aufbauen();
            if (offen) Pc.zuschauen(this, neu, 1000);
            if (an("sperre", true) && !erlaubt()) fragen(1);
            else Dienst.anpassen(this);
        });
    }

    private boolean erlaubt() {
        return getSystemService(NotificationManager.class).areNotificationsEnabled();
    }

    /** Erlaubnis für die Benachrichtigung mit dem Stummknopf */
    private void fragen(int code) {
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, code);
        } else {
            erlaubnisSeite();
        }
    }

    private void erlaubnisSeite() {
        startActivity(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, getPackageName()));
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] namen, int[] antwort) {
        super.onRequestPermissionsResult(code, namen, antwort);
        // Leer heißt: Frage wurde unterbrochen, zum Beispiel durch Drehen
        if (antwort.length > 0 && antwort[0] != PackageManager.PERMISSION_GRANTED) {
            // Aus den Einstellungen (2) und endgültig abgelehnt: Android fragt nicht mehr, dann hilft nur noch dessen eigene Seite
            if (code == 2 && !shouldShowRequestPermissionRationale(namen[0])) erlaubnisSeite();
            else Pc.prefs(this).edit().putBoolean("sperre", false).apply();
        }
        Dienst.anpassen(this);
        optionenZeigen();
    }

    // ------------------------------------------------------------ Hauptansicht

    private View haupt() {
        LinearLayout s = spalte(0);
        LinearLayout kopf = zeile(12);
        kopf.setPadding(rand(), dp(16), rand(), dp(8));
        logo = bild(R.drawable.logo, 36, 0);
        kopf.addView(logo);
        LinearLayout titel = spalte(0);
        titel.addView(text("MicTool", 18, TEXT, true));
        lage = text("", 14, MATT, false);
        titel.addView(lage);
        kopf.addView(titel, new LinearLayout.LayoutParams(0, INHALT, 1));
        s.addView(kopf);

        // Quer steht der Knopf links neben den Mikros
        boolean breit = quer();
        LinearLayout eins = breit ? zeile(24) : spalte(24);
        eins.setPadding(rand(), dp(16), rand(), dp(16));
        rund = spalte(4);
        rund.setGravity(Gravity.CENTER);
        // Auf niedrigen Bildschirmen kleiner, damit er ohne Rollen ganz zu sehen ist
        int hoch = getResources().getConfiguration().screenHeightDp;
        int d = Math.max(144, Math.min(256, breit ? hoch - 148 - (int) (44 * schrift()) : hoch - 320));
        rund.setPadding(dp(d / 8f), dp(8), dp(d / 8f), dp(8));
        rundBild = bild(R.drawable.ic_mic, d < 208 ? 40 : 56, TEXT);
        rund.addView(rundBild);
        rundText = begrenzt(text("", 22, TEXT, true), 22 * d / 256f);
        rundText.setGravity(Gravity.CENTER);
        rund.addView(rundText);
        rundHinweis = begrenzt(text("", 14, MATT, false), Math.max(11, 14 * d / 256f));
        rundHinweis.setGravity(Gravity.CENTER);
        rund.addView(rundHinweis);
        rund.setOnClickListener(this::schalten);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(dp(d), dp(d));
        p.gravity = breit ? Gravity.CENTER_VERTICAL : Gravity.CENTER_HORIZONTAL;
        if (!breit) p.topMargin = p.bottomMargin = dp(16);
        eins.addView(rund, p);
        mikros = spalte(8);
        eins.addView(mikros, breit ? new LinearLayout.LayoutParams(0, INHALT, 1) : new LinearLayout.LayoutParams(VOLL, INHALT));

        sounds = spalte(8);
        sounds.setPadding(rand(), dp(16), rand(), dp(16));
        einstellungen = spalte(8);
        einstellungen.setPadding(rand(), dp(16), rand(), dp(16));
        optionen = "";
        seiten = new View[] {rollen(eins), rollen(sounds), rollen(einstellungen)};
        FrameLayout mitte = new FrameLayout(this);
        for (View v : seiten) mitte.addView(v);
        s.addView(mitte, new LinearLayout.LayoutParams(VOLL, 0, 1));

        LinearLayout unten = zeile(0);
        unten.setBackgroundColor(FLAECHE);
        unten.setPadding(dp(8), dp(4), dp(8), dp(4));
        int[] bilder = {R.drawable.ic_mic, R.drawable.ic_music, R.drawable.ic_sliders};
        String[] namen = {"Mikros", "Sounds", "Einstellungen"};
        reiter = new LinearLayout[3];
        for (int i = 0; i < 3; i++) {
            int k = i;
            LinearLayout r = spalte(4);
            r.setGravity(Gravity.CENTER);
            FrameLayout f = new FrameLayout(this);
            f.addView(bild(bilder[i], 24, TEXT), new FrameLayout.LayoutParams(dp(24), dp(24), Gravity.CENTER));
            r.addView(f, new LinearLayout.LayoutParams(dp(64), dp(32)));
            TextView t = begrenzt(text(namen[i], 12, TEXT, false), 12);
            t.setGravity(Gravity.CENTER);
            t.setSingleLine(true);
            r.addView(t, new LinearLayout.LayoutParams(VOLL, INHALT));
            r.setBackground(druck(form(FLAECHE, 0, 12)));
            r.setOnClickListener(v -> blaettern(k));
            r.setPadding(0, dp(6), 0, dp(6));
            r.setMinimumHeight(dp(64));
            unten.addView(r, new LinearLayout.LayoutParams(0, INHALT, 1));
            reiter[i] = r;
        }
        s.addView(unten);
        blaettern(seite);
        return s;
    }

    private void blaettern(int k) {
        seite = k;
        for (int i = 0; i < 3; i++) {
            boolean da = i == k;
            seiten[i].setVisibility(da ? View.VISIBLE : View.GONE);
            FrameLayout f = (FrameLayout) reiter[i].getChildAt(0);
            f.setBackground(da ? form(TON, 0, 16) : null);
            ((ImageView) f.getChildAt(0)).setImageTintList(ColorStateList.valueOf(da ? GOLD : MATT));
            ((TextView) reiter[i].getChildAt(1)).setTextColor(da ? TEXT : MATT);
            reiter[i].setSelected(da);
        }
        if (k == 2) optionenZeigen();
    }

    /** Wird nach jeder Antwort des PCs aufgerufen */
    private void zeigen() {
        if (rund == null) return;
        Pc.Stand s = Pc.stand;
        boolean da = Pc.lage == Pc.Lage.DA && s != null, still = da && s.still(), rot = da && s.stumm;
        logo.setImageResource(still ? R.drawable.logo_stumm : R.drawable.logo);
        setzen(lage, da ? "Mit dem PC verbunden" : Pc.lage == Pc.Lage.WARTET ? "Verbinde …" : Pc.lage == Pc.Lage.FREMD ? "Der Code gilt nicht mehr" : "Keine Verbindung", da ? GRUEN : Pc.lage == Pc.Lage.WARTET ? MATT : ROT);

        if (rund.getTag() == null || (Boolean) rund.getTag() != rot) {
            rund.setTag(rot);
            GradientDrawable g = form(rot ? ROTGRUND : KARTE, rot ? ROTRAND : RAND, 128);
            rund.setBackground(druck(g));
        }
        rund.setEnabled(da);
        rund.setAlpha(da ? 1f : 0.6f);
        rundBild.setImageResource(still ? R.drawable.ic_mic_off : R.drawable.ic_mic);
        rundBild.setImageTintList(ColorStateList.valueOf(rot ? ROTTEXT : TEXT));
        setzen(rundText, da ? s.text() : Pc.lage == Pc.Lage.WARTET ? "Verbinde …" : "Nicht verbunden", rot ? ROTTEXT : TEXT);
        String hinweis = Pc.lage == Pc.Lage.FREMD ? "Scanne den Code am PC neu" : !da ? "Läuft MicTool, und bist du im selben WLAN?" : s.stumm ? "Tippen zum Freigeben" : s.einzeln() ? "Unten wieder freigeben" : "Tippen zum Stummschalten";
        setzen(rundHinweis, hinweis, rot ? ROTTEXT : MATT);

        List<Pc.Mikro> l = da ? s.mikros : java.util.Collections.emptyList();
        anzahl(mikros, l.size(), this::mikroZeile);
        for (int i = 0; i < l.size(); i++) {
            Pc.Mikro m = l.get(i);
            LinearLayout z = (LinearLayout) mikros.getChildAt(i), t = (LinearLayout) z.getChildAt(0);
            boolean stumm = s.stumm || m.stumm;
            setzen((TextView) t.getChildAt(0), m.name, TEXT);
            setzen((TextView) t.getChildAt(1), m.weg ? "Nicht verbunden" : stumm ? "Stumm" : "An", m.weg ? MATT : stumm ? ROT : GRUEN);
            TextView b = (TextView) z.getChildAt(1);
            // Sind alle stumm, hilft nur der große Knopf
            b.setVisibility(s.stumm && !m.stumm ? (eng() ? View.GONE : View.INVISIBLE) : View.VISIBLE);
            setzen(b, m.stumm ? "Freigeben" : "Stummschalten", m.stumm ? ROTTEXT : TEXT);
            faerben(b, m.stumm ? ROTGRUND : KNOPF);
            b.setContentDescription(m.name + " " + (m.stumm ? "freigeben" : "stummschalten"));
            b.setOnClickListener(v -> {
                spueren(v);
                Pc.senden(this, "mikro/" + m.id + (m.stumm ? "/aus" : "/an"));
            });
        }
        soundsZeigen(da ? s : null);
        if (seite == 2) optionenZeigen();
    }

    private View mikroZeile() {
        LinearLayout k = karte();
        k.setPadding(dp(16), dp(8), dp(8), dp(8));
        LinearLayout t = spalte(0);
        TextView n = text("", 16, TEXT, false);
        n.setMaxLines(2);
        n.setEllipsize(TextUtils.TruncateAt.END);
        t.addView(n);
        t.addView(text("", 14, GRUEN, false));
        TextView b = knopf("", KNOPF, TEXT);
        b.setTextSize(14);
        b.setPadding(dp(12), 0, dp(12), 0);
        if (eng()) {
            // Große Schrift: Knopf unter den Namen, sonst bliebe für den kein Platz
            k.setOrientation(LinearLayout.VERTICAL);
            k.setPadding(dp(16), dp(12), dp(16), dp(16));
            k.addView(t, new LinearLayout.LayoutParams(VOLL, INHALT));
            k.addView(b, new LinearLayout.LayoutParams(VOLL, INHALT));
            return k;
        }
        k.addView(t, new LinearLayout.LayoutParams(0, INHALT, 1));
        // Immer so breit wie das längere Wort, damit beim Umschalten nichts springt
        int w = (int) Math.ceil(b.getPaint().measureText("Stummschalten")) + dp(24);
        k.addView(b, new LinearLayout.LayoutParams(Math.max(w, dp(128)), INHALT));
        return k;
    }

    /** Nebeneinander, so viele wie gut passen, darunter "Alle stoppen" */
    private void soundsZeigen(Pc.Stand s) {
        int spalten = breite() >= 560 ? 4 : eng() ? 1 : 2, n = s == null ? 0 : s.sounds.size(), reihen = (n + spalten - 1) / spalten;
        if (sounds.getChildCount() == 0) {
            sounds.addView(text("", 16, MATT, false));
            sounds.addView(spalte(8));
            TextView alle = knopf("Alle stoppen", KNOPF, TEXT);
            alle.setOnClickListener(v -> {
                spueren(v);
                Pc.senden(this, "stopp");
            });
            sounds.addView(alle, new LinearLayout.LayoutParams(VOLL, INHALT));
        }
        TextView leer = (TextView) sounds.getChildAt(0);
        leer.setVisibility(n == 0 ? View.VISIBLE : View.GONE);
        setzen(leer, s == null ? "Nicht verbunden" : "Noch keine Sounds. Füge am PC im Soundboard welche hinzu.", MATT);
        sounds.getChildAt(2).setVisibility(n == 0 ? View.GONE : View.VISIBLE);
        LinearLayout gitter = (LinearLayout) sounds.getChildAt(1);
        anzahl(gitter, reihen, () -> {
            LinearLayout r = zeile(8);
            for (int i = 0; i < spalten; i++) {
                TextView b = knopf("", KARTE, TEXT);
                b.setGravity(Gravity.CENTER_VERTICAL);
                b.setMinHeight(dp(spalten == 1 ? 64 : 88));
                b.setPadding(dp(16), dp(12), dp(16), dp(12));
                b.setMaxLines(3);
                // Lange Namen mit Trennstrich umbrechen
                b.setTextLocale(java.util.Locale.GERMAN);
                b.setHyphenationFrequency(android.text.Layout.HYPHENATION_FREQUENCY_FULL);
                b.setBreakStrategy(android.text.Layout.BREAK_STRATEGY_HIGH_QUALITY);
                b.setEllipsize(TextUtils.TruncateAt.END);
                r.addView(b, new LinearLayout.LayoutParams(0, VOLL, 1));
            }
            return r;
        });
        for (int i = 0; i < reihen * spalten; i++) {
            TextView b = (TextView) ((LinearLayout) gitter.getChildAt(i / spalten)).getChildAt(i % spalten);
            b.setVisibility(i < n ? View.VISIBLE : View.INVISIBLE);
            if (i >= n) continue;
            Pc.Sound x = s.sounds.get(i);
            setzen(b, x.name, x.an ? GOLD : TEXT);
            faerben(b, x.an ? TON : KARTE);
            b.setContentDescription(x.name + (x.an ? " stoppen" : " abspielen"));
            b.setOnClickListener(v -> {
                spueren(v);
                Pc.senden(this, (x.an ? "stopp/" : "sound/") + x.id);
            });
        }
    }

    // ------------------------------------------------------------ Einstellungen

    private void optionenZeigen() {
        // Beim Trennen ist der PC schon weg, die Ansicht aber noch da
        if (rund == null || Pc.adresse(this) == null) return;
        SharedPreferences p = Pc.prefs(this);
        boolean neuer = Pc.lage == Pc.Lage.DA && Pc.stand != null && Pc.stand.app > fassung(), sperre = p.getBoolean("sperre", true) && erlaubt();
        String jetzt = neuer + " " + sperre + p.getAll();
        // Nur neu bauen, wenn sich etwas geändert hat, sonst springt die Seite beim Rollen
        if (jetzt.equals(optionen)) return;
        optionen = jetzt;
        einstellungen.removeAllViews();
        if (neuer) {
            LinearLayout k = karte();
            k.setBackground(form(KARTE, 0xffd68600, 12));
            LinearLayout t = spalte(0);
            t.addView(text("Neue Fassung der App", 16, TEXT, true));
            t.addView(text("Laden und einfach drüber installieren", 14, MATT, false));
            k.addView(t, new LinearLayout.LayoutParams(0, INHALT, 1));
            TextView b = knopf("Laden", TEXT, DUNKEL);
            b.setOnClickListener(v -> starten(new Intent(Intent.ACTION_VIEW, Uri.parse(Pc.adresse(this).url() + "app"))));
            k.addView(b);
            einstellungen.addView(k);
        }
        option("Beim Tippen vibrieren", "Du spürst, dass es geklappt hat", "vibrieren", p.getBoolean("vibrieren", true));
        option("Auf dem Sperrbildschirm zeigen", "Stummschalten ohne Entsperren", "sperre", sperre);
        option("Bildschirm anlassen", "Solange die App offen ist", "wach", p.getBoolean("wach", false));
        option("Lautstärketaste schaltet stumm", "Nur solange die App offen ist", "taste", p.getBoolean("taste", false));
        if (Build.VERSION.SDK_INT >= 33) {
            zeileMitText("Kachel hinzufügen", "Stummschalten in den Schnelleinstellungen", v -> getSystemService(StatusBarManager.class).requestAddTileService(
                new ComponentName(this, Kachel.class), "MicTool", Icon.createWithResource(this, R.drawable.ic_mic), getMainExecutor(), r -> {}));
        } else {
            zeileMitText("Kachel", "Schnelleinstellungen öffnen, bearbeiten und MicTool nach oben ziehen", null);
        }
        zeileMitText("Anderen PC verbinden", "Jetzt: " + Pc.adresse(this).ip, v -> new AlertDialog.Builder(this)
            .setMessage("Verbindung zu diesem PC trennen?")
            .setPositiveButton("Trennen", (d, w) -> {
                Pc.merken(this, null);
                Dienst.anpassen(this);
                seite = 0;
                aufbauen();
            })
            .setNegativeButton("Abbrechen", null)
            .show());
    }

    @SuppressWarnings("deprecation")
    private int fassung() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionCode;
        } catch (PackageManager.NameNotFoundException e) {
            return Integer.MAX_VALUE;
        }
    }

    private void starten(Intent i) {
        try {
            startActivity(i);
        } catch (android.content.ActivityNotFoundException e) {
            new AlertDialog.Builder(this).setMessage("Dafür fehlt ein Browser.").setPositiveButton("Schließen", null).show();
        }
    }

    private LinearLayout zeileMitText(String name, String dazu, View.OnClickListener tun) {
        LinearLayout k = karte();
        k.setMinimumHeight(dp(72));
        LinearLayout t = spalte(0);
        t.addView(text(name, 16, TEXT, false));
        t.addView(text(dazu, 14, MATT, false));
        k.addView(t, new LinearLayout.LayoutParams(0, INHALT, 1));
        if (tun != null) {
            k.setBackground(druck(form(KARTE, 0, 12)));
            k.setOnClickListener(tun);
        }
        einstellungen.addView(k);
        return k;
    }

    private void option(String name, String dazu, String merke, boolean an) {
        CheckBox h = new CheckBox(this);
        h.setChecked(an);
        h.setButtonTintList(new ColorStateList(new int[][] {{android.R.attr.state_checked}, {}}, new int[] {0xffd68600, MATT}));
        // Die ganze Zeile schaltet, der Haken zeigt es nur
        h.setClickable(false);
        h.setFocusable(false);
        LinearLayout k = zeileMitText(name, dazu, v -> {
            spueren(v);
            Pc.prefs(this).edit().putBoolean(merke, !an).apply();
            if (merke.equals("sperre")) {
                if (!an && !erlaubt()) fragen(2);
                Dienst.anpassen(this);
            }
            wach();
            optionenZeigen();
        });
        k.addView(h);
        k.setContentDescription(name + ", " + (an ? "an" : "aus"));
    }

    // ------------------------------------------------------------ Bausteine

    private int dp(float v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private int breite() {
        return getResources().getConfiguration().screenWidthDp;
    }

    private boolean quer() {
        return breite() >= 560 && breite() > getResources().getConfiguration().screenHeightDp;
    }

    /** Auf breiten Bildschirmen bleibt der Inhalt in der Mitte und lesbar schmal */
    private int rand() {
        return dp(Math.max(16, (breite() - (quer() ? 840 : 640)) / 2f));
    }

    private float schrift() {
        return getResources().getConfiguration().fontScale;
    }

    /** Schmaler Bildschirm oder große Schrift: Text und Knopf passen nicht mehr nebeneinander */
    private boolean eng() {
        return breite() / schrift() < 280;
    }

    /** Wächst höchstens um ein Drittel mit der Schriftgröße des Handys, für Texte in festen Formen */
    private TextView begrenzt(TextView t, float groesse) {
        t.setTextSize(TypedValue.COMPLEX_UNIT_DIP, groesse * Math.min(schrift(), 1.3f));
        return t;
    }

    private static void setzen(TextView t, String s, int farbe) {
        if (!TextUtils.equals(t.getText(), s)) t.setText(s);
        t.setTextColor(farbe);
    }

    private interface Bau {
        View neu();
    }

    /** Vorhandene Zeilen wiederverwenden, damit ein Tippen nie auf einer gerade ersetzten Zeile landet */
    private static void anzahl(LinearLayout l, int n, Bau b) {
        while (l.getChildCount() > n) l.removeViewAt(l.getChildCount() - 1);
        while (l.getChildCount() < n) l.addView(b.neu());
    }

    private GradientDrawable form(int farbe, int rand, float rund) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(farbe);
        g.setCornerRadius(dp(rund));
        if (rand != 0) g.setStroke(dp(rund > 100 ? 6 : 1), rand);
        return g;
    }

    private static Drawable druck(GradientDrawable g) {
        return new RippleDrawable(ColorStateList.valueOf(0x33ffffff), g, null);
    }

    private void faerben(TextView b, int farbe) {
        if (b.getTag() instanceof Integer && (Integer) b.getTag() == farbe) return;
        b.setTag(farbe);
        b.setBackground(druck(form(farbe, 0, 8)));
    }

    /** Untereinander, mit festem Abstand */
    private LinearLayout spalte(int abstand) {
        return reihe(LinearLayout.VERTICAL, abstand);
    }

    private LinearLayout zeile(int abstand) {
        LinearLayout l = reihe(LinearLayout.HORIZONTAL, abstand);
        l.setGravity(Gravity.CENTER_VERTICAL);
        return l;
    }

    private LinearLayout reihe(int richtung, int abstand) {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(richtung);
        if (abstand > 0) {
            GradientDrawable g = new GradientDrawable();
            g.setSize(dp(abstand), dp(abstand));
            g.setColor(0);
            l.setDividerDrawable(g);
            l.setShowDividers(LinearLayout.SHOW_DIVIDER_MIDDLE);
        }
        return l;
    }

    private LinearLayout karte() {
        LinearLayout k = zeile(12);
        k.setPadding(dp(16), dp(12), dp(12), dp(12));
        k.setBackground(form(KARTE, 0, 12));
        return k;
    }

    private View rollen(View v) {
        ScrollView s = new ScrollView(this);
        s.setFillViewport(true);
        s.addView(v, new FrameLayout.LayoutParams(VOLL, INHALT));
        return s;
    }

    private TextView text(String s, int groesse, int farbe, boolean fett) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(groesse);
        t.setTextColor(farbe);
        if (fett) t.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        return t;
    }

    private TextView knopf(String s, int grund, int farbe) {
        TextView t = text(s, 16, farbe, true);
        t.setGravity(Gravity.CENTER);
        t.setMinHeight(dp(48));
        t.setPadding(dp(16), dp(8), dp(16), dp(8));
        faerben(t, grund);
        return t;
    }

    private ImageView bild(int was, int groesse, int farbe) {
        ImageView i = new ImageView(this);
        i.setImageResource(was);
        if (farbe != 0) i.setImageTintList(ColorStateList.valueOf(farbe));
        i.setLayoutParams(new LinearLayout.LayoutParams(dp(groesse), dp(groesse)));
        return i;
    }
}
