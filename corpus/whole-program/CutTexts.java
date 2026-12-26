import java.util.*;
import java.util.regex.*;

/** Texts that are cut where a search says, whatever letters they have. */
public class CutTexts {
    private static final Pattern ENTITY = Pattern.compile("&(#x?)?([a-z0-9]+);");
    private static final Pattern MARKER = Pattern.compile("^(\\d+)([.)])");
    private static final Map<String, String> NAMES = Map.of("amp", "&", "auml", "ä", "hearts", "♥");

    interface Replacer {
        void replace(String found, StringBuilder out);
    }

    static String replaceAll(Pattern p, String s, Replacer replacer) {
        Matcher matcher = p.matcher(s);
        if (!matcher.find()) return s;
        StringBuilder out = new StringBuilder(s.length() + 16);
        int last = 0;
        do {
            out.append(s, last, matcher.start());
            replacer.replace(matcher.group(), out);
            last = matcher.end();
        } while (matcher.find());
        if (last != s.length()) out.append(s, last, s.length());
        return out.toString();
    }

    static String escaped(String line) {
        StringBuilder out = new StringBuilder();
        Matcher m = MARKER.matcher(line);
        if (m.find()) {
            out.append(m.group(1)).append('\\').append(m.group(2));
            line = line.substring(m.end());
        }
        out.append(line);
        return out.toString();
    }

    static String[] pair(String s) {
        int at = s.indexOf('=');
        if (at < 0) return new String[] {s, ""};
        return new String[] {s.substring(0, at), s.substring(at + 1)};
    }

    static String ending(String path) {
        int slash = path.lastIndexOf('/');
        String name = path.substring(slash + 1);
        int dot = name.lastIndexOf('.');
        return dot == -1 ? "" : name.substring(dot);
    }

    static int column(String s, char c) {
        int at = s.indexOf(c);
        return at + 1;
    }

    public static void main(String[] args) {
        String text = "Ä &amp; B&auml;r — &hearts; &nix; ü";
        System.out.println(replaceAll(ENTITY, text, (found, out) -> {
            String name = found.substring(1, found.length() - 1);
            out.append(NAMES.getOrDefault(name, "?" + name));
        }));
        System.out.println(replaceAll(ENTITY, "keine Entität", (found, out) -> out.append('!')));
        for (String s : new String[] {"12) zwölf", "3. drei", "über 4."}) System.out.println(escaped(s));
        for (String s : new String[] {"größe=5 °C", "leer", "=", "a=b=ç"}) System.out.println(String.join("|", pair(s)));
        for (String s : new String[] {"/häuser/tür.größe", "/ä/ö", "ß.txt"}) System.out.println("[" + ending(s) + "]");
        System.out.println(column("äöü=", '=') + " " + text.length());
    }
}
