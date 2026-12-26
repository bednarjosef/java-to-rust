import java.util.*;
/** Arrays that a loop fills by position, and loops that go through a list from its end. */
public class ArraysFromTheirNumbers {
    static int[] squares(int n) { int[] s = new int[n]; for (int i = 0; i < n; i++) s[i] = i * i; return s; }
    static int[] squares2(int n) { int[] s = new int[n]; for (int i = 0; i < s.length; i++) { s[i] = i * i; } return s; }
    static int[] shifted(int[] a) { int[] s = new int[a.length]; for (int i = 0; i < a.length; i++) { int x = a[i] + 1; s[i] = x * 2; } return s; }
    static int[] prefix(int[] a) { int[] s = new int[a.length + 1]; for (int i = 0; i < a.length; i++) s[i + 1] = s[i] + a[i]; return s; }
    static String back(String s) { StringBuilder sb = new StringBuilder(); for (int i = s.length() - 1; i >= 0; i--) sb.append(s.charAt(i)); return sb.toString(); }
    static int last(int[] a, int v) { for (int i = a.length - 1; i >= 0; i--) if (a[i] == v) return i; return -1; }
    static int down(int[] a) { int r = 0; for (int i = a.length - 1; i >= 0; i--) r = r * 10 + a[i]; return r; }
    static void scale(int[] a, int k) { for (int i = 0; i < a.length; i++) a[i] *= k; }
    static int[] neg(int[] a) { int[] s = new int[a.length]; for (int i = 0; i < a.length; i++) s[i] = -a[i]; return s; }
    public static void main(String[] args) {
        int[] squares = new int[5];
        for (int i = 0; i < squares.length; i++) squares[i] = i * i;
        System.out.println(Arrays.toString(squares));
        int[] a = squares(4);
        scale(a, 2);
        System.out.println(Arrays.toString(a) + Arrays.toString(squares2(6)) + Arrays.toString(shifted(a)) + Arrays.toString(prefix(a)) + Arrays.toString(neg(a)));
        System.out.println(back("hello") + last(a, 2) + down(new int[] {1, 2, 3}));
        double[] halves = new double[3];
        for (int i = 0; i < halves.length; i++) halves[i] = i / 2.0;
        double sum = 0;
        for (double h : halves) sum += h;
        System.out.println(sum);
        List<String> parts = new ArrayList<>(List.of("x", "y", "z"));
        for (int i = parts.size() - 1; i >= 0; i--) System.out.print(parts.get(i));
        System.out.println();
    }
}
