import java.util.*;
import java.util.stream.*;

/** Classes that are lists themselves, handed to what wants a list. */
public class OwnLists {
    static class Problem {
        final int at; final String what;
        Problem(int at, String what) { this.at = at; this.what = what; }
        @Override public String toString() { return at + ":" + what; }
    }
    /** A list that takes no more than it may. */
    static class Problems extends ArrayList<Problem> {
        private final int most;
        Problems(int most) { this.most = most; }
        boolean canAdd() { return size() < most; }
        void report(int at, String what) { if (canAdd()) add(new Problem(at, what)); }
        Problem worst() {
            Problem worst = null;
            for (Problem p : this) if (worst == null || p.at > worst.at) worst = p;
            return worst;
        }
    }
    static class Words extends ArrayList<String> {
        int added;
        Words(Collection<String> words) { super(words); }
        Words() { super(4); }
        @Override public boolean add(String w) { added++; return super.add(w.toLowerCase()); }
        Words longer(int than) {
            Words out = new Words();
            for (String w : this) if (w.length() > than) out.add(w);
            return out;
        }
        String joined() { return String.join("-", this); }
    }
    static class Plain extends ArrayList<String> {
        String first() { return isEmpty() ? "-" : get(0); }
    }
    static int letters(List<String> words) {
        int n = 0;
        for (String w : words) n += w.length();
        return n;
    }
    public static void main(String[] args) {
        Problems problems = new Problems(3);
        for (int i = 0; i < 5; i++) problems.report(i * 7 % 5, "p" + i);
        System.out.println(problems + " " + problems.worst() + " " + problems.size() + problems.canAdd());
        System.out.println(problems.get(1).what + problems.isEmpty());
        Words words = new Words(List.of("One", "three", "Seven"));
        words.add("ELEVEN");
        System.out.println(words + " " + words.added + " " + words.longer(3) + " " + words.joined());
        List<String> all = new ArrayList<>(words);
        all.addAll(words.longer(4));
        System.out.println(all + " " + letters(words) + " " + words.stream().filter(w -> w.contains("e")).collect(Collectors.toList()));
        words.remove(0);
        words.removeIf(w -> w.startsWith("t"));
        System.out.println(words.contains("eleven") + " " + words.indexOf("eleven") + " " + words);
        Plain gathered = Stream.of("a", "bb", "ccc").filter(w -> w.length() != 2).collect(Collectors.toCollection(Plain::new));
        System.out.println(gathered.first() + gathered);
        words.clear();
        System.out.println(words.isEmpty());
    }
}
