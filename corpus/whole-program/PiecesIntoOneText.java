import java.util.*;
/** Texts put together from parts of objects, from lists and from the same piece many times. */
public class PiecesIntoOneText {
    record Item(String name, char mark) {}
    static String names(List<Item> all) { StringBuilder sb = new StringBuilder(); for (Item i : all) sb.append(i.name()); return sb.toString(); }
    static String marks(List<Item> all) { StringBuilder sb = new StringBuilder(); for (Item i : all) if (i.mark() != 'x') sb.append(i.mark()); return sb.toString(); }
    static String cat(List<String> parts) { StringBuilder sb = new StringBuilder(); for (String p : parts) sb.append(p); return sb.toString(); }
    static String long_(List<String> parts) { StringBuilder sb = new StringBuilder(); for (String p : parts) if (p.length() > 1) sb.append(p); sb.append('!'); return sb.toString(); }
    static String of(char[] cs) { StringBuilder sb = new StringBuilder(); for (char c : cs) sb.append(c); return sb.toString(); }
    static String subs(String s, int n) { StringBuilder sb = new StringBuilder(); for (int i = 0; i + n <= s.length(); i += n) sb.append(s.substring(i, i + 1)); return sb.toString(); }
    static String stars(int n) { StringBuilder sb = new StringBuilder(); for (int i = 0; i < n; i++) sb.append('*'); return sb.toString(); }
    static String rep(String s, int n) { StringBuilder sb = new StringBuilder(); for (int i = 0; i < n; i++) sb.append(s); return sb.toString(); }
    static String letters(int n) { StringBuilder sb = new StringBuilder(); for (int i = 0; i < n; i++) sb.append((char) ('a' + i)); return sb.toString(); }
    static String mixed(String s) { StringBuilder sb = new StringBuilder(); for (int i = 0; i < s.length(); i++) { char c = s.charAt(i); sb.append(i % 2 == 0 ? Character.toUpperCase(c) : c); } return sb.toString(); }
    static String two(String s) { StringBuilder sb = new StringBuilder(); for (char c : s.toCharArray()) { sb.append(c).append(c); } return sb.toString(); }
    public static void main(String[] args) {
        List<Item> all = new ArrayList<>();
        List<String> texts = new ArrayList<>();
        for (int i = 0; i < 3; i++) { all.add(new Item("n" + i, (char) ('w' + i))); texts.add("t".repeat(i)); }
        System.out.println(names(all) + marks(all) + cat(texts) + long_(texts) + of("abc".toCharArray()) + subs("abcdef", 2) + stars(4) + rep("ab", 2) + letters(5) + mixed("hello") + two("xy"));
        StringBuilder sb = new StringBuilder();
        for (String t : texts) sb.append(t);
        int n = sb.length();
        System.out.println(n + sb.toString());
    }
}
