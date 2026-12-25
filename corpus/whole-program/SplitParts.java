import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Parts of split texts that are kept, looked at, changed and outlive the text; and counting in maps. */
public class SplitParts {
    static String longest(String line) {
        String[] words = line.split(" ");
        String longest = "";
        for (String word : words) {
            if (word.length() > longest.length()) {
                longest = word;
            }
        }
        return longest;
    }

    static List<String> fields(String line) {
        String[] parts = line.trim().split(",");
        List<String> fields = new ArrayList<>();
        for (int i = 0; i < parts.length; i++) {
            String part = parts[i];
            if (part.equals("x") || part.isEmpty()) {
                continue;
            }
            fields.add(part + i);
        }
        return fields;
    }

    static String lowered(String line) {
        String[] parts = line.toLowerCase().split(";", 3);
        return parts.length + ":" + parts[0] + "/" + parts[parts.length - 1];
    }

    static String replaced(String line) {
        String text = line;
        String[] parts = text.split(" ");
        text = parts[1] + " " + parts[0];
        String[] again = text.split(" ");
        again[0] = "new";
        return text + "|" + String.join("+", again);
    }

    static int sum(String line) {
        String[] numbers = line.split("\\s+");
        int sum = 0;
        for (String number : numbers) {
            sum = sum * 10 + Integer.parseInt(number);
        }
        switch (numbers[0]) {
            case "7":
                return -sum;
            default:
                return sum;
        }
    }

    public static void main(String[] args) {
        System.out.println(longest("the quick brownish fox"));
        System.out.println(fields(" a,x,,b c,d ") + " " + lowered("A;B;C;D") + " " + replaced("one two"));
        System.out.println(sum("7 8  9") + " " + sum("1 2"));
        Map<String, Integer> counts = new TreeMap<>();
        Map<Integer, Long> totals = new HashMap<>();
        for (String line : new String[] {"a b a", "c a b"}) {
            for (String word : line.split(" ")) {
                counts.put(word, counts.getOrDefault(word, 0) + 1);
                totals.put(word.length(), totals.getOrDefault(word.length(), 5L) + word.charAt(0));
                counts.put("size", counts.getOrDefault("size", 0) + counts.size());
            }
        }
        System.out.println(counts + " " + totals);
    }
}
