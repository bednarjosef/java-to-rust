import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;
import java.util.stream.Stream;

public class Tables {
    private static final ObjectMapper MAPPER = new ObjectMapper();

    record Row(String table, String name, int index, String kind, Map<String, JsonNode> columns, Integer id) {
        int number(String column) {
            JsonNode value = columns.get(column);
            return value == null ? 0 : value.asInt();
        }

        String text(String column) {
            JsonNode value = columns.get(column);
            return value == null || value.isNull() ? "" : value.asText();
        }
    }

    record Table(String name, String version, Map<String, Row> rows) {}

    static List<Path> files(Path folder) {
        try (Stream<Path> listing = Files.list(folder)) {
            return listing.filter(p -> p.getFileName().toString().endsWith(".json")).sorted().toList();
        } catch (IOException e) {
            throw new UncheckedIOException("Failed to list " + folder, e);
        }
    }

    static JsonNode read(Path file) {
        try {
            return MAPPER.readTree(file.toFile());
        } catch (IOException e) {
            throw new UncheckedIOException("Failed to read " + file, e);
        }
    }

    static Table readTable(JsonNode document) {
        Map<String, Row> rows = new LinkedHashMap<>();
        for (Iterator<Map.Entry<String, JsonNode>> it = document.path("rows").fields(); it.hasNext(); ) {
            Map.Entry<String, JsonNode> entry = it.next();
            JsonNode row = entry.getValue();
            Map<String, JsonNode> columns = new LinkedHashMap<>();
            row.path("columns").fields().forEachRemaining(c -> columns.put(c.getKey(), c.getValue()));
            JsonNode kind = row.path("class");
            rows.put(entry.getKey(), new Row(document.path("table").asText(), entry.getKey(), row.path("index").asInt(),
                    kind.isNull() || kind.isMissingNode() ? null : kind.asText(), columns,
                    row.has("global_id") ? row.get("global_id").asInt() : null));
        }
        return new Table(document.path("table").asText(), document.path("version").asText(), rows);
    }

    /** The words of a document that is a list of them, or one text with commas. */
    static List<String> words(JsonNode written) {
        List<String> words = new ArrayList<>();
        if (written.isArray()) {
            written.forEach(word -> words.add(word.asText()));
        } else {
            words.addAll(List.of(written.asText().split(",")));
        }
        return words;
    }

    static int letters(JsonNode written) {
        int letters = 0;
        for (JsonNode word : written.isArray() ? written : List.of(written)) {
            letters += word.asText().length();
        }
        return letters;
    }

    public static void main(String[] args) throws IOException {
        Path folder = Path.of(args.length > 0 ? args[0] : "tables");
        Map<String, Table> tables = new TreeMap<>();
        for (Path file : files(folder)) {
            JsonNode document = read(file);
            System.out.println(file.getFileName() + " is of version " + document.path("version").asText());
            if (document.has("table")) {
                Table table = readTable(document);
                tables.put(table.name(), table);
            }
        }
        for (Table table : tables.values()) {
            System.out.println(table.name() + ": " + table.rows().size() + " rows");
            for (Row row : table.rows().values()) {
                System.out.println("  " + row.index() + " " + row.name() + " " + row.kind() + " " + row.id()
                        + " columns " + row.columns().size() + " speed " + row.number("Speed") + " " + row.text("Name"));
            }
        }
        JsonNode list = MAPPER.readTree("{\"numbers\": [1, 2.5, 3], \"on\": true, \"name\": \"x\"}");
        double sum = 0;
        for (JsonNode number : list.get("numbers")) {
            sum += number.asDouble();
        }
        System.out.println(sum + " " + list.get("on").asBoolean() + " " + list.get("name") + " " + list.path("no").asInt(7)
                + " " + list.path("numbers").size() + " " + list);
        for (String text : List.of("[\"air\", \"ground\"]", "\"air,ground,water\"")) {
            JsonNode written = MAPPER.readTree(text);
            System.out.println(words(written) + " " + letters(written));
        }
    }
}
