import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** What stands in for something that is missing: a text, a list, an object, a number of an array. */
public class OneOrTheOther {
    static class Page {
        String title;
        List<Integer> notes;
        int[] sizes;
        Map<String, Integer> counts;
        Page next;
        final String[] tags = new String[3];

        Page(String title) {
            this.title = title;
        }
    }

    static String heading(Page p) {
        return p.title == null ? "untitled" : p.title;
    }

    static String numbered(Page p, int i) {
        return p.title != null ? p.title : "page " + i;
    }

    static int total(Page p) {
        int sum = 0;
        for (int note : p.notes == null ? new ArrayList<Integer>() : p.notes) {
            sum += note;
        }
        return sum;
    }

    static int notes(Page p) {
        List<Integer> notes = p.notes == null ? List.of() : p.notes;
        return notes.size() * 10 + (notes.isEmpty() ? 0 : notes.get(0));
    }

    static int widest(Page p) {
        int most = 0;
        for (int size : p.sizes == null ? new int[] {7} : p.sizes) {
            most = Math.max(most, size);
        }
        return most + (p.sizes != null ? p.sizes : new int[0]).length;
    }

    static int count(Page p, String word) {
        Map<String, Integer> counts = p.counts == null ? new HashMap<>() : p.counts;
        return counts.getOrDefault(word, -1) + counts.size();
    }

    static String tag(Page p, int i) {
        String tag = p.tags[i] == null ? "-" : p.tags[i];
        return tag + tag.length();
    }

    static String shown(Page p) {
        return heading(p) + "," + numbered(p, 2) + "," + total(p) + "," + notes(p) + "," + widest(p) + ","
                + count(p, "a") + "," + tag(p, 1);
    }

    static void note(Page p, int value) {
        List<Integer> notes = p.notes == null ? new ArrayList<>() : p.notes;
        notes.add(value);
    }

    public static void main(String[] args) {
        Page empty = new Page(null);
        Page full = new Page("Rust" + args.length);
        full.notes = new ArrayList<>(List.of(4, 5));
        full.sizes = new int[] {3, 8, args.length};
        full.counts = Map.of("a", 11);
        full.tags[1] = "new";
        full.next = empty;
        note(full, 6);
        note(empty, 6);
        for (Page p : new Page[] {empty, full}) {
            Page after = p.next == null ? p : p.next;
            System.out.println(shown(p) + " then " + heading(after));
        }
        System.out.println(String.join("/", heading(full), "b", "" + full.notes.size()));
    }
}
