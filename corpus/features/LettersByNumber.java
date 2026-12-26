/** Loops that take letters out of texts by their number, and texts with letters beyond ASCII. */
public class LettersByNumber {
    static class Pattern {
        private final String text;

        Pattern(String text) { this.text = text; }

        int find(String in) {
            int m = text.length();
            int n = in.length();
            for (int i = 0; i <= n - m; i++) {
                int j = 0;
                while (j < m && in.charAt(i + j) == text.charAt(j)) j++;
                if (j == m) return i;
            }
            return -1;
        }
    }

    static boolean same(String text, int from, int to) {
        while (from < to) {
            if (text.charAt(from++) != text.charAt(to--)) return false;
        }
        return true;
    }

    static int palindromes(String text) {
        if (text == null) return 0;
        int found = 0;
        for (int i = 0; i < text.length(); i++) {
            for (int j = i + 1; j < text.length(); j++) {
                if (text.charAt(i) == text.charAt(j) && same(text, i, j)) found++;
            }
        }
        return found;
    }

    public static void main(String[] args) {
        System.out.println(new Pattern("né").find("une année née") + " " + new Pattern("ü").find("une année"));
        System.out.println(palindromes("été où") + " " + palindromes("abba") + " " + palindromes(null));
    }
}
