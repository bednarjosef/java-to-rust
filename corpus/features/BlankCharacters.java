/** Characters that part words, and which of them only take up room. */
public class BlankCharacters {
    static int blanks(String text) {
        int found = 0;
        for (int i = 0; i < text.length(); i++) {
            if (Character.isSpaceChar(text.charAt(i))) {
                found++;
            }
        }
        return found;
    }

    static int parts(String text) {
        int found = 0;
        for (int i = 0; i < text.length(); i++) {
            if (Character.isWhitespace(text.charAt(i))) {
                found++;
            }
        }
        return found;
    }

    public static void main(String[] args) {
        System.out.println(blanks(" a\tb c\n d\u2003e") + " " + parts(" a\tb c\n d\u2003e"));
        char tab = args.length == 0 ? '\t' : 'x';
        System.out.println(Character.isSpaceChar(tab) + " " + Character.isWhitespace(tab));
        int next = args.length + 0x2028;
        System.out.println(Character.isSpaceChar(next) + " " + !Character.isSpaceChar(next + 5));
        System.out.println(Integer.parseInt("42", 10) + Integer.parseInt("42", 5) + Long.parseLong("-42", 10));
    }
}
