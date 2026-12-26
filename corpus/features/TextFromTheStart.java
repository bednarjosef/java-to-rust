public class TextFromTheStart {
    static class Log {
        final StringBuilder all = new StringBuilder();
        final StringBuilder more;
        Log(String first) { all.append("begin ").append(first); more = new StringBuilder("more"); }
        void add(String s) { all.append(s); more.append(s.length()); }
    }
    static String joined(int n) {
        StringBuilder sb = new StringBuilder();
        sb.append("n: ");
        for (int i = 0; i < n; i++) sb.append(i);
        return sb.toString();
    }
    static String named(String name, int n) {
        StringBuilder sb = new StringBuilder();
        sb.append(name);
        while (n-- > 0) sb.append('!');
        return sb.toString();
    }
    static String numbered(int n) {
        StringBuilder sb = new StringBuilder();
        sb.append(n).append(", ");
        if (n > 3) sb.append("large");
        return sb.toString();
    }
    public static void main(String[] args) {
        Log log = new Log("x");
        log.add("abc");
        System.out.println(log.all + " " + log.more + joined(4) + named("a", 2) + numbered(4) + numbered(2));
    }
}
