import java.util.*;

/** Whether something is one of a few constants. */
public class OneOfAFew {
    enum Kind { A, B, C }
    static boolean vowel(char c) { return List.of('a', 'e', 'i', 'o', 'u').contains(c); }
    static boolean small(int n) { return Set.of(1, 2, 3).contains(n); }
    static boolean known(String s) { return Set.of("x", "y").contains(s); }
    static boolean one(String s) { return List.of("only").contains(s) || !Set.of("a", "b").contains(s); }
    static boolean kind(Kind k) { return EnumSet.of(Kind.A, Kind.C).contains(k); }
    public static void main(String[] args) {
        int n = 0;
        for (char c : "sequoia tree".toCharArray()) if (vowel(c)) n++;
        for (int i = 0; i < 6; i++) if (small(i)) n += 10;
        for (String s : "x y z only a".split(" ")) { if (known(s)) n += 100; if (one(s)) n += 1000; }
        for (Kind k : Kind.values()) if (kind(k)) n += 10000;
        System.out.println(n);
        Long l = 3L;
        System.out.println(List.of(1L, 2L, 3L).contains(l) + " " + List.of(1, 2).contains(n % 5));
        String maybe = n > 5 ? null : "x";
        System.out.println(Arrays.asList("x", "y").contains(maybe));
    }
}
