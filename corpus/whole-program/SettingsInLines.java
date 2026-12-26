import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.StringReader;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.Properties;
import java.util.TreeMap;
import java.util.TreeSet;

/** Reads settings from lines of names and values. */
public class SettingsInLines {
    private static final String TEXT = """
            # how it looks
            color = red
            size:12
            \ttitle   A long title
            ! nothing
            path=C:\\\\temp\\\\new
            list = one, \\
                   two, \\
                   three
            empty=
            tab\\ name=a\\tb
            accent=caf\\u00e9
            """;

    private final Properties settings;

    SettingsInLines(Properties settings) {
        this.settings = settings;
    }

    int number(String name, int other) {
        String value = settings.getProperty(name);
        return value == null ? other : Integer.parseInt(value.trim());
    }

    boolean isOn(String name) {
        return Boolean.parseBoolean(settings.getProperty(name, "false"));
    }

    public static void main(String[] args) throws IOException {
        Properties first = new Properties();
        first.setProperty("color", "blue");
        first.setProperty("shown", "true");
        Properties all = new Properties(first);
        all.load(new StringReader(TEXT));
        SettingsInLines it = new SettingsInLines(all);
        System.out.println(it.number("size", 3) + " " + it.number("width", 80) + " " + it.isOn("shown") + " " + it.isOn("hidden"));
        for (String name : new TreeSet<>(all.stringPropertyNames())) {
            System.out.println(name + "=[" + all.getProperty(name) + "]");
        }
        Properties second = new Properties();
        second.load(new ByteArrayInputStream("a=1\nb = 2\r\nc".getBytes(StandardCharsets.UTF_8)));
        Map<String, String> sorted = new TreeMap<>();
        for (Map.Entry<Object, Object> e : second.entrySet()) {
            sorted.put((String) e.getKey(), e.getValue() + "!");
        }
        System.out.println(sorted + " " + second.size() + " " + second.containsKey("c") + " " + second.getProperty("d"));
    }
}
