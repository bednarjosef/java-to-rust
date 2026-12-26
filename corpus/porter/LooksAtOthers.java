import java.util.*;

/** Objects that only look at what somebody else has: a comparison of two lists, a printer of a tree. */
public class LooksAtOthers {
    /** The lines that two versions of a text have in common. */
    static final class Comparison {
        private final List<String> before;
        private final List<String> after;
        private final int[][] common;

        Comparison(List<String> before, List<String> after) {
            this.before = before;
            this.after = after;
            this.common = new int[before.size() + 1][after.size() + 1];
            for (int i = before.size() - 1; i >= 0; i--) {
                for (int j = after.size() - 1; j >= 0; j--) {
                    common[i][j] = before.get(i).equals(after.get(j))
                            ? common[i + 1][j + 1] + 1
                            : Math.max(common[i + 1][j], common[i][j + 1]);
                }
            }
        }

        int same() { return common[0][0]; }

        void print() {
            int i = 0, j = 0;
            while (i < before.size() || j < after.size()) {
                if (i < before.size() && j < after.size() && before.get(i).equals(after.get(j))) {
                    System.out.println("  " + before.get(i));
                    i++;
                    j++;
                } else if (j == after.size() || i < before.size() && common[i + 1][j] >= common[i][j + 1]) {
                    System.out.println("- " + before.get(i++));
                } else {
                    System.out.println("+ " + after.get(j++));
                }
            }
        }
    }

    static final class Folder {
        final String name;
        final int size;
        final List<Folder> inside = new ArrayList<>();

        Folder(String name, int size) {
            this.name = name;
            this.size = size;
        }

        int total() {
            int sum = size;
            for (Folder f : inside) sum += f.total();
            return sum;
        }
    }

    /** Prints a folder with all that is in it, and how much of the whole each is. */
    static final class FolderPrinter {
        private final Folder top;
        private final Map<String, String> notes;
        private final int whole;
        private int lines;

        FolderPrinter(Folder top, Map<String, String> notes) {
            this.top = top;
            this.notes = notes;
            this.whole = top.total();
        }

        int print() {
            print(top, 0);
            return lines;
        }

        private void print(Folder folder, int depth) {
            lines++;
            String note = notes.get(folder.name);
            System.out.println("  ".repeat(depth) + folder.name + " " + 100 * folder.total() / whole + "%"
                    + (note == null ? "" : " (" + note + ")"));
            for (Folder f : folder.inside) print(f, depth + 1);
        }
    }

    static List<String> lines(String text) {
        return new ArrayList<>(Arrays.asList(text.split(" ")));
    }

    public static void main(String[] args) {
        List<String> first = lines("a b c d e f");
        List<String> second = lines("a c x d f g");
        Comparison comparison = new Comparison(first, second);
        System.out.println(comparison.same() + " of " + first.size() + " and " + second.size());
        comparison.print();
        second.add("e");
        Comparison again = new Comparison(second, first);
        System.out.println(again.same() + " of " + second.size());

        Folder home = new Folder("home", 10);
        Folder music = new Folder("music", 50);
        music.inside.add(new Folder("old", 25));
        home.inside.add(music);
        home.inside.add(new Folder("mail", 15));
        Map<String, String> notes = new HashMap<>();
        notes.put("music", "loud");
        System.out.println(new FolderPrinter(home, notes).print() + " folders");
        home.inside.add(new Folder("films", 100));
        notes.put("films", "large");
        FolderPrinter printer = new FolderPrinter(home, notes);
        System.out.println(printer.print() + " folders, " + home.total() + " and " + notes.size() + " notes");
    }
}
