import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** What a failure says is kept, once or more than once, and lists that may not be there are walked. */
public class FailuresThatAreKept {
    static class Cell {
        double value;
        String error;
    }

    static class Refused extends Exception {
        Refused(String message) {
            super(message);
        }
    }

    static final Map<String, Cell> CELLS = new HashMap<>();
    static final Map<String, List<Integer>> SIZES = new HashMap<>();
    static final List<String> LOG = new ArrayList<>();

    static double measure(String text) throws Refused {
        if (text.isEmpty()) {
            throw new Refused("nothing in " + LOG.size());
        }
        SIZES.computeIfAbsent(text.substring(0, 1), k -> new ArrayList<>()).add(text.length());
        return text.length() / 2.0;
    }

    static void run(String text) {
        Cell cell = CELLS.computeIfAbsent(text, k -> new Cell());
        try {
            cell.value = measure(text);
            cell.error = null;
        } catch (Refused e) {
            cell.error = e.getMessage();
        }
        try {
            measure(text);
        } catch (Refused e) {
            LOG.add(e.getMessage());
            for (int i = 0; i < 2; i++) {
                LOG.add(e.getMessage() + "!");
            }
        }
        try {
            measure(text);
        } catch (Refused e) {
            for (int i = 0; i < 2; i++) {
                LOG.add(e.getMessage());
            }
        }
    }

    static int sum(String first) {
        int sum = 0;
        for (int size : SIZES.getOrDefault(first, List.of())) {
            sum += size;
        }
        for (int size : SIZES.getOrDefault(first, new ArrayList<>())) {
            sum *= size;
        }
        return sum;
    }

    public static void main(String[] args) {
        run("abc");
        run("");
        run("bc");
        for (String text : new String[] {"abc", "", "bc"}) {
            System.out.println(CELLS.get(text).value + " " + CELLS.get(text).error);
        }
        System.out.println(LOG);
        System.out.println(sum("a") + " " + sum("b") + " " + sum("c"));
    }
}
