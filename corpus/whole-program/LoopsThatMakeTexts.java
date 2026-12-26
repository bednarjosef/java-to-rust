import java.util.*;
/** Texts that a loop puts together from characters, and loops that look for something. */
public class LoopsThatMakeTexts {
    static int first(int[] a, int v) { for (int i = 0; i < a.length; i++) if (a[i] == v) return i; return -1; }
    static String same(String s) { StringBuilder sb = new StringBuilder(); for (int i = 0; i < s.length(); i++) sb.append(s.charAt(i)); return sb.toString(); }
    static String up(String s) { StringBuilder sb = new StringBuilder(); for (char c : s.toCharArray()) sb.append(Character.toUpperCase(c)); return sb.toString(); }
    static String only(String s) { StringBuilder sb = new StringBuilder(); for (char c : s.toCharArray()) { if (Character.isLetter(c)) { sb.append(c); } } return sb.toString(); }
    static String shift(String s, int k) { StringBuilder sb = new StringBuilder(); for (char c : s.toCharArray()) { sb.append((char) ('a' + (c - 'a' + k) % 26)); } return sb.toString(); }
    static String cat(List<String> parts) { StringBuilder sb = new StringBuilder(); for (String p : parts) sb.append(p); return sb.toString(); }
    static String cat2(List<String> parts) { StringBuilder sb = new StringBuilder(); for (String p : parts) sb.append(p).append(';'); return sb.toString(); }
    static String cat3(int n) { StringBuilder sb = new StringBuilder(); for (int i = 0; i < n; i++) sb.append(i); return sb.toString(); }
    static boolean pal(String s) { for (int i = 0; i < s.length() / 2; i++) if (s.charAt(i) != s.charAt(s.length() - 1 - i)) return false; return true; }
    static int count(String s, char x) { int n = 0; for (int i = s.length() - 1; i >= 0; i--) if (s.charAt(i) == x) n++; return n; }
    static int value(String bits) { int v = 0, p = 1; for (int i = bits.length() - 1; i >= 0; i--) { v += (bits.charAt(i) - '0') * p; p *= 2; } return v; }
    static int[] rev(int[] a) { int[] r = new int[a.length]; for (int i = 0; i < a.length; i++) r[i] = a[a.length - 1 - i]; return r; }
    static List<Integer> revl(List<Integer> a) { List<Integer> r = new ArrayList<>(); for (int i = a.size() - 1; i >= 0; i--) r.add(a.get(i)); return r; }
    public static void main(String[] args) {
        System.out.println(first(new int[] {4, 5}, 5) + same("abc") + up("abc") + only("a1b2") + shift("xyz", 2) + cat(List.of("p", "q")) + cat2(List.of("p", "q")) + cat3(4) + pal("abba") + count("banana", 'a') + value("101") + Arrays.toString(rev(new int[] {1, 2, 3})) + revl(List.of(1, 2, 3)));
    }
}
