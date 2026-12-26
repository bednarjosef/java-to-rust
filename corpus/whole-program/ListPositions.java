import java.util.ArrayList;
import java.util.LinkedList;
import java.util.List;
import java.util.ListIterator;

/** Goes through lists with a ListIterator: forward, backward, and to change what it is at. */
public class ListPositions {
    record Edit(int at, String text) {}

    private final List<Edit> edits = new ArrayList<>();

    List<Edit> edits() {
        edits.sort((a, b) -> Integer.compare(a.at, b.at));
        return edits;
    }

    /** From the last one to the first, so that the places of the others stay right. */
    void apply(List<String> lines) {
        ListIterator<Edit> it = edits().listIterator(edits.size());
        while (it.hasPrevious()) {
            Edit edit = it.previous();
            if (edit.text == null) {
                lines.remove(edit.at);
            } else {
                lines.add(edit.at, edit.text);
            }
        }
    }

    static void withoutBlanks(List<String> lines) {
        for (ListIterator<String> it = lines.listIterator(); it.hasNext();) {
            String line = it.next();
            if (line.isBlank()) {
                it.remove();
            } else if (line.startsWith("\t")) {
                it.set("    " + line.substring(1));
            } else if (line.endsWith("{")) {
                it.add("    // begin");
            }
        }
    }

    static String numbered(List<String> lines) {
        StringBuilder out = new StringBuilder();
        ListIterator<String> walk = lines.listIterator();
        while (walk.hasNext()) {
            int number = walk.nextIndex() + 1;
            out.append(number).append(walk.hasPrevious() ? " " : "* ").append(walk.next()).append('\n');
        }
        return out.toString();
    }

    /** To the first number that is larger than the limit, then back over the even ones. */
    static int around(List<Integer> numbers, int limit) {
        ListIterator<Integer> it = numbers.listIterator();
        while (it.hasNext()) {
            if (it.next() > limit) {
                it.remove();
                break;
            }
        }
        int sum = 0;
        while (it.hasPrevious()) {
            int number = it.previous();
            if (number % 2 != 0) {
                it.set(number * 10);
                break;
            }
            sum += number;
        }
        return sum;
    }

    public static void main(String[] args) {
        ListPositions patch = new ListPositions();
        patch.edits.add(new Edit(3, "\treturn x;"));
        patch.edits.add(new Edit(0, null));
        patch.edits.add(new Edit(1, "int f(int x) {"));
        List<String> lines = new ArrayList<>(List.of("int g() {", "", "}", "  "));
        patch.apply(lines);
        withoutBlanks(lines);
        System.out.print(numbered(lines));
        List<Integer> numbers = new LinkedList<>(List.of(3, 5, 4, 6, 9, 1));
        System.out.println(around(numbers, 6) + " " + numbers);
    }
}
