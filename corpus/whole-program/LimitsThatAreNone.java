import java.util.*;

/** Settings that are the same in every object, and a next one that is there or is looked for. */
public class LimitsThatAreNone {
    static final class Format {
        private final boolean trailing;
        private final long maxRows;
        private final String name;
        Format(boolean trailing, long maxRows, String name) { this.trailing = trailing; this.maxRows = maxRows; this.name = name; }
        boolean getTrailing() { return trailing; }
        long getMaxRows() { return maxRows; }
        boolean useMaxRows() { return getMaxRows() > 0; }
        boolean limit(long row) { return !useMaxRows() || row <= getMaxRows(); }
        String name() { return name; }
    }
    private final Format format;
    private final List<String> row = new ArrayList<>();
    private boolean quoted;
    private long count;
    private String current;
    private final Deque<String> left = new ArrayDeque<>(List.of("a", "b", "c"));
    LimitsThatAreNone(Format f) { format = f; }
    private void add(String input, boolean last) {
        if (last && input.isEmpty() && format.getTrailing() && !quoted) {
            return;
        }
        quoted = input.length() > 3;
        row.add(input);
    }
    private String more() {
        if (format.limit(count + 1)) { count++; return left.poll(); }
        return null;
    }
    boolean has() {
        if (current == null) current = more();
        return current != null;
    }
    String next() {
        String next = current;
        current = null;
        if (next == null) {
            next = more();
            if (next == null) {
                throw new NoSuchElementException("No more");
            }
        }
        return next;
    }
    public static void main(String[] args) {
        for (String n : List.of("one", "two")) {
            LimitsThatAreNone f = new LimitsThatAreNone(new Format(false, 0, n));
            f.add("abcd", false);
            f.add("", n.length() > 2);
            f.add("x", true);
            System.out.println(f.row + f.format.name());
            f.has();
            System.out.println(f.next() + f.next());
            while (f.has()) System.out.println(f.next());
        }
    }
}
