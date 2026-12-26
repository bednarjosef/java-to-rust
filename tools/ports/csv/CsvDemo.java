import java.io.IOException;
import java.io.StringReader;
import java.io.UncheckedIOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import org.apache.commons.csv.CSVFormat;
import org.apache.commons.csv.CSVParser;
import org.apache.commons.csv.CSVPrinter;
import org.apache.commons.csv.CSVRecord;
import org.apache.commons.csv.QuoteMode;

public class CsvDemo {
    static final String PEOPLE = "id,name,\"home town\",born\r\n"
            + "1,Ada,\"London, England\",1815\r\n"
            + "2,\"Grace \"\"Amazing\"\" Hopper\",New York,1906\r\n"
            + "3,Alan,,1912\r\n"
            + "4,\"Edsger\nWybe\",Rotterdam,1930\r\n";

    static void people() throws IOException {
        CSVFormat format = CSVFormat.DEFAULT.builder().setHeader().setSkipHeaderRecord(true).get();
        try (CSVParser parser = CSVParser.parse(PEOPLE, format)) {
            System.out.println(parser.getHeaderNames());
            int sum = 0;
            for (CSVRecord record : parser) {
                sum += Integer.parseInt(record.get("born"));
                System.out.println(record.getRecordNumber() + ": " + record.get("name").replace("\n", "|") + " from <"
                        + record.get("home town") + "> " + record.isConsistent() + " " + record.size() + " line " + parser.getCurrentLineNumber());
            }
            System.out.println("sum " + sum);
        }
    }

    static List<List<String>> read(String text, CSVFormat format) throws IOException {
        List<List<String>> rows = new ArrayList<>();
        try (CSVParser parser = format.parse(new StringReader(text))) {
            for (CSVRecord record : parser.getRecords()) {
                List<String> row = new ArrayList<>();
                for (String value : record) {
                    row.add(value);
                }
                rows.add(row);
            }
        }
        return rows;
    }

    static void write(String name, CSVFormat format) throws IOException {
        StringBuilder out = new StringBuilder();
        try (CSVPrinter printer = new CSVPrinter(out, format)) {
            printer.printRecord("plain", 42, 2.5, null, true);
            printer.printRecord("with, comma", "with \"quotes\"", "two\nlines", "", "tab\there");
            printer.printRecord(Arrays.asList("a", " b ", "#c", "d\\e"));
            printer.printComment("a remark");
            printer.print("last");
            printer.print(7L);
            printer.println();
        }
        System.out.println("--- " + name);
        System.out.println(out.toString().replace("\r", "\\r").replace("\t", "\\t"));
    }

    public static void main(String[] args) throws IOException {
        people();
        System.out.println(read("a\tb c\t\\N\nx\\ty\tz\t\n", CSVFormat.TDF));
        System.out.println(read("a\tb c\t\\N\nx\\ty\tz\t\n", CSVFormat.MYSQL));
        System.out.println(read("a;'b;c';d # not\n# remark\n\n e ; f ;'it''s'", CSVFormat.newFormat(';').builder()
                .setQuote('\'').setCommentMarker('#').setIgnoreSurroundingSpaces(true).setIgnoreEmptyLines(true).get()));
        write("default", CSVFormat.DEFAULT);
        write("excel", CSVFormat.EXCEL);
        write("mysql", CSVFormat.MYSQL);
        write("unix", CSVFormat.INFORMIX_UNLOAD);
        write("all", CSVFormat.DEFAULT.builder().setQuoteMode(QuoteMode.ALL_NON_NULL).setNullString("NULL")
                .setRecordSeparator('\n').setCommentMarker('#').get());
        write("some", CSVFormat.RFC4180.builder().setQuoteMode(QuoteMode.NON_NUMERIC).setCommentMarker('#').get());
        CSVFormat named = CSVFormat.DEFAULT.builder().setHeader("x", "y").setTrim(true).get();
        for (CSVRecord record : CSVParser.parse(" 1 , 2 \n 3, 4", named)) {
            Map<String, String> map = record.toMap();
            System.out.println(map.get("x") + "/" + map.get("y") + " " + record.isMapped("z") + " " + record.isSet("y"));
        }
        try {
            read("a,\"b\"c,d", CSVFormat.DEFAULT);
        } catch (UncheckedIOException e) {
            System.out.println(e.getCause().getMessage());
        }
        try {
            CSVFormat.DEFAULT.builder().setDelimiter('"').get();
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
