import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Words that are equal if their text is, beside signs that are only equal to themselves, which know each other. */
public class FoundByName {
    interface Entry {
        String shown();
    }

    static class Word implements Entry {
        final String text;
        Sign first;
        int uses;

        Word(String text) {
            this.text = text;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Word w && w.text.equals(text);
        }

        @Override
        public int hashCode() {
            return text.hashCode();
        }

        public String shown() {
            return text + (first == null ? "" : " of " + first.shown()) + " " + uses;
        }
    }

    static class Sign implements Entry {
        final Word word;
        final int number;
        Sign outer;

        Sign(Word word, int number, Sign outer) {
            this.word = word;
            this.number = number;
            this.outer = outer;
            word.uses++;
            if (word.first == null) {
                word.first = this;
            }
        }

        public String shown() {
            return "#" + number;
        }
    }

    static class Table {
        final Map<Word, List<Sign>> signs = new HashMap<>();
        final Set<Sign> seen = new HashSet<>();
        final List<Entry> all = new ArrayList<>();

        void add(Sign sign) {
            signs.computeIfAbsent(sign.word, w -> new ArrayList<>()).add(sign);
            all.add(sign.word);
            all.add(sign);
        }

        int count(Word word) {
            List<Sign> found = signs.get(word);
            return found == null ? 0 : found.size();
        }

        int depth(Sign sign) {
            int depth = 0;
            for (Sign s = sign; s != null && seen.add(s); s = s.outer) {
                depth++;
            }
            return depth;
        }
    }

    public static void main(String[] args) {
        Table table = new Table();
        Word a = new Word("a");
        Sign one = new Sign(a, 1, null);
        Sign two = new Sign(new Word("b"), 2, one);
        Sign three = new Sign(new Word("a"), 3, two);
        for (Sign s : List.of(one, two, three)) {
            table.add(s);
        }
        System.out.println(table.count(a) + " " + table.count(new Word("b")) + " " + table.count(new Word("c")));
        System.out.println(table.depth(two) + " " + table.depth(three) + " " + table.seen.contains(three));
        System.out.println(table.signs.size() + " " + table.signs.containsKey(two.word));
        System.out.println(table.all.indexOf(three.word) + " " + table.all.contains(new Word("b")) + " " + table.all.indexOf(three));
        for (Entry e : table.all) {
            System.out.println(e.shown());
        }
        a.first = two;
        System.out.println(one.word.shown() + ", " + three.word.shown() + " " + one.word.equals(three.word));
    }
}
