/** An array of characters is a text where Java takes it for one: printed, appended, inserted, made a String. */
public class CharArraysAsText {
    static char[] letters(int n) {
        char[] out = new char[n];
        for (int i = 0; i < n; i++) {
            out[i] = (char) ('a' + i);
        }
        return out;
    }

    public static void main(String[] args) {
        char[] w = letters(5);
        System.out.println(w);
        System.out.print(w);
        System.out.println();
        StringBuilder sb = new StringBuilder("x");
        sb.append(w).append('-').append(w, 1, 2);
        sb.insert(1, w);
        for (int i = 0; i < 3; i++) {
            sb.append(w, i, 2);
        }
        System.out.println(sb);
        System.out.println(String.valueOf(w) + new String(w) + new String(w, 1, 2) + String.copyValueOf(w));
        System.out.println(String.valueOf(w, 0, 2) + "|" + String.valueOf(w, 3, w.length - 3));
    }
}
