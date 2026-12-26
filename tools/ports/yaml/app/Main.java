package app;

import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import org.snakeyaml.engine.v2.api.Dump;
import org.snakeyaml.engine.v2.api.DumpSettings;
import org.snakeyaml.engine.v2.api.Load;
import org.snakeyaml.engine.v2.api.LoadSettings;
import org.snakeyaml.engine.v2.common.FlowStyle;
import org.snakeyaml.engine.v2.exceptions.MarkedYamlEngineException;

/** Reads YAML, walks what it holds, and writes it again. */
public class Main {
    private static final String TEXT = "# a shop\nname: Corner shop\nopen: true\nrating: 4.5\nowner: &ann\n  first: Ann\n  age: 41\nstaff:\n  - *ann\n  - {first: Bob, age: 0x1F}\n"
        + "notes: |\n  two\n  lines\nfolded: >-\n  one\n  line\nnothing: ~\n\"quoted key\": 'it''s'\nlist: [1, 2, three]\n";

    private static void show(Object value, String indent) {
        if (value instanceof Map) {
            for (Map.Entry<?, ?> e : ((Map<?, ?>) value).entrySet()) {
                System.out.println(indent + e.getKey() + ":");
                show(e.getValue(), indent + "  ");
            }
        } else if (value instanceof List) {
            for (Object item : (List<?>) value) {
                System.out.println(indent + "-");
                show(item, indent + "  ");
            }
        } else if (value instanceof Integer) {
            System.out.println(indent + ((Integer) value + 1));
        } else {
            System.out.println(indent + value);
        }
    }

    public static void main(String[] args) {
        Load load = new Load(LoadSettings.builder().setLabel("shop").build());
        Object shop = load.loadFromString(TEXT);
        show(shop, "");
        for (Object document : load.loadAllFromString("--- 1\n--- two\n---\n- 3\n")) {
            System.out.println(document);
        }
        Map<String, Object> out = new LinkedHashMap<>();
        out.put("title", "Report: \"first\"");
        out.put("values", Arrays.asList(1, 2.5, true, null, "yes"));
        out.put("text", "a\nb\n");
        out.put("empty", new LinkedHashMap<String, Object>());
        System.out.print(new Dump(DumpSettings.builder().build()).dumpToString(out));
        System.out.print(new Dump(DumpSettings.builder().setDefaultFlowStyle(FlowStyle.BLOCK).setIndent(4).build()).dumpToString(out));
        try {
            load.loadFromString("a: [1, 2\nb: 3\n");
        } catch (MarkedYamlEngineException e) {
            System.out.println(e.getMessage());
        }
    }
}
