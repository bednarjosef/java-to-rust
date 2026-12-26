package library.java.util;

import java.io.IOException;
import java.util.Collections;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import library.java.io.InputStream;
import library.java.io.Reader;

/** Settings by their names, and the lines that they are written in: {@code color = red}. */
public class Properties {
    private final Map<Object, Object> all = new HashMap<>();
    private final Properties others;

    public Properties() {
        this(null);
    }

    /** {@code others}: what holds where nothing is said here. */
    public Properties(Properties others) {
        this.others = others;
    }

    public String getProperty(String name) {
        if (all.get(name) instanceof String value) {
            return value;
        }
        return others == null ? null : others.getProperty(name);
    }

    public String getProperty(String name, String other) {
        String value = getProperty(name);
        return value == null ? other : value;
    }

    public Object setProperty(String name, String value) {
        return all.put(name, value);
    }

    public Object put(Object name, Object value) {
        return all.put(name, value);
    }

    public Object get(Object name) {
        return all.get(name);
    }

    public Object remove(Object name) {
        return all.remove(name);
    }

    public boolean containsKey(Object name) {
        return all.containsKey(name);
    }

    /** The names, those of the settings that hold where nothing is said here included. */
    public Enumeration<?> propertyNames() {
        return Collections.enumeration(stringPropertyNames());
    }

    public int size() {
        return all.size();
    }

    public boolean isEmpty() {
        return all.isEmpty();
    }

    public void clear() {
        all.clear();
    }

    public Set<Object> keySet() {
        return all.keySet();
    }

    public Set<Map.Entry<Object, Object>> entrySet() {
        return all.entrySet();
    }

    /** The names of all texts, those of the others, too. */
    public Set<String> stringPropertyNames() {
        Set<String> names = others == null ? new HashSet<>() : others.stringPropertyNames();
        for (Map.Entry<Object, Object> each : all.entrySet()) {
            if (each.getKey() instanceof String name && each.getValue() instanceof String) {
                names.add(name);
            }
        }
        return names;
    }

    public void load(Reader in) throws IOException {
        StringBuilder text = new StringBuilder();
        for (int c = in.read(); c >= 0; c = in.read()) {
            text.append((char) c);
        }
        read(text.toString());
    }

    /** Each byte is a character. */
    public void load(InputStream in) throws IOException {
        StringBuilder text = new StringBuilder();
        for (int c = in.read(); c >= 0; c = in.read()) {
            text.append((char) c);
        }
        read(text.toString());
    }

    private void read(String text) {
        StringBuilder whole = new StringBuilder();
        boolean more = false;
        for (String line : text.lines().toList()) {
            int start = space(line, 0);
            if (!more && (start == line.length() || line.charAt(start) == '#' || line.charAt(start) == '!')) {
                continue;
            }
            int end = line.length();
            while (end > start && line.charAt(end - 1) == '\\') {
                end--;
            }
            // A line whose last sign is a backslash that is not one of a pair goes on in the next one.
            more = (line.length() - end) % 2 == 1;
            whole.append(line, start, more ? line.length() - 1 : line.length());
            if (!more) {
                enter(whole.toString());
                whole.setLength(0);
            }
        }
        if (whole.length() > 0) {
            enter(whole.toString());
        }
    }

    /** Where the first sign from {@code at} on is that is no space. */
    private static int space(String line, int at) {
        while (at < line.length() && (line.charAt(at) == ' ' || line.charAt(at) == '\t' || line.charAt(at) == '\f')) {
            at++;
        }
        return at;
    }

    private void enter(String line) {
        int end = 0;
        while (end < line.length() && " \t\f=:".indexOf(line.charAt(end)) < 0) {
            end += line.charAt(end) == '\\' ? 2 : 1;
        }
        end = Math.min(end, line.length());
        int start = space(line, end);
        if (start < line.length() && (line.charAt(start) == '=' || line.charAt(start) == ':')) {
            start = space(line, start + 1);
        }
        all.put(plain(line.substring(0, end)), plain(line.substring(start)));
    }

    /** The text without the ways in which signs are written that would mean something else. */
    private static String plain(String text) {
        if (text.indexOf('\\') < 0) {
            return text;
        }
        StringBuilder out = new StringBuilder();
        int i = 0;
        while (i < text.length()) {
            char c = text.charAt(i);
            char next = i + 1 < text.length() ? text.charAt(i + 1) : '\\';
            if (c != '\\') {
                out.append(c);
                i++;
            } else if (next == 'u') {
                if (i + 6 > text.length()) {
                    throw new IllegalArgumentException("Malformed \\uxxxx encoding.");
                }
                out.append((char) Integer.parseInt(text.substring(i + 2, i + 6), 16));
                i += 6;
            } else {
                switch (next) {
                    case 't' -> out.append('\t');
                    case 'n' -> out.append('\n');
                    case 'r' -> out.append('\r');
                    case 'f' -> out.append('\f');
                    default -> out.append(next);
                }
                i += 2;
            }
        }
        return out.toString();
    }

    @Override
    public String toString() {
        return all.toString();
    }
}
