package de.mictool.app;

/** Adresse des PCs samt Schlüssel, zum Beispiel 192.168.0.5:47370 und 32 Zeichen. Nur Heimnetz-Adressen. */
final class Adresse {
    final String ip;
    final int port;
    final String schluessel;

    private Adresse(String ip, int port, String schluessel) {
        this.ip = ip;
        this.port = port;
        this.schluessel = schluessel;
    }

    /** Nimmt "http://ip:port/schlüssel/", "mictool://pc/ip:port/schlüssel" und dasselbe ohne Anfang. Sonst null. */
    static Adresse lesen(String s) {
        if (s == null) return null;
        s = s.trim();
        for (String anfang : new String[] {"http://", "mictool://pc/"}) {
            if (s.startsWith(anfang)) s = s.substring(anfang.length());
        }
        String[] teile = s.split("[/?#]");
        if (teile.length < 2 || !teile[1].matches("[0-9a-f]{32}")) return null;
        String[] ziel = teile[0].split(":", -1);
        if (ziel.length != 2 || !ziel[1].matches("[0-9]{1,5}")) return null;
        int port = Integer.parseInt(ziel[1]);
        if (port < 1 || port > 65535 || !daheim(ziel[0])) return null;
        return new Adresse(ziel[0], port, teile[1]);
    }

    /** Dieselben Netze wie at_home in remote.rs */
    static boolean daheim(String ip) {
        if (!ip.matches("(0|[1-9][0-9]{0,2})(\\.(0|[1-9][0-9]{0,2})){3}")) return false;
        String[] t = ip.split("\\.");
        int[] b = new int[4];
        for (int i = 0; i < 4; i++) {
            b[i] = Integer.parseInt(t[i]);
            if (b[i] > 255) return false;
        }
        return b[0] == 10 || b[0] == 127 || (b[0] == 192 && b[1] == 168) || (b[0] == 172 && b[1] >= 16 && b[1] < 32) || (b[0] == 169 && b[1] == 254);
    }

    String url() {
        return "http://" + this + "/";
    }

    @Override
    public String toString() {
        return ip + ":" + port + "/" + schluessel;
    }
}
