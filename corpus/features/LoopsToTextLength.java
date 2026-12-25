/** Loops over the positions of a text that stop before its length, at it, or short of it. */
public class LoopsToTextLength {
    static int fields(String line, char separator) {
        int fields = 0;
        int start = 0;
        for (int i = 0; i <= line.length(); i++) {
            if (i == line.length() || line.charAt(i) == separator) {
                System.out.println(i + " [" + line.substring(start, i) + "]");
                start = i + 1;
                fields++;
            }
        }
        return fields;
    }

    static int longestRun(String text) {
        int longest = 0;
        int run = 0;
        for (int i = 0; i <= text.length(); i++) {
            char c = i < text.length() ? text.charAt(i) : ' ';
            if (c == ' ') {
                longest = Math.max(longest, run);
                run = 0;
            } else {
                run++;
            }
        }
        return longest;
    }

    static int before(String text, char wanted) {
        int found = 0;
        for (int i = 0; i < text.length(); i++) {
            if (text.charAt(i) == wanted) {
                found += i;
            }
        }
        return found;
    }

    static int unlike(String text, char wanted) {
        int found = 0;
        for (int i = 0; i != text.length(); i++) {
            if (text.charAt(i) != wanted) {
                found++;
            }
        }
        return found;
    }

    static int pairs(String text) {
        int found = 0;
        for (int i = 0; i <= text.length() - 2; i++) {
            if (text.charAt(i) == text.charAt(i + 1)) {
                found++;
            }
        }
        return found;
    }

    public static void main(String[] args) {
        String[] lines = {"a,bc,,def", "", ",", "one"};
        for (String line : lines) {
            System.out.println(fields(line, ',') + " " + before(line, ',') + " " + unlike(line, ',') + " " + pairs(line));
        }
        System.out.println(longestRun("to be or perhaps") + " " + longestRun("") + " " + longestRun("whole"));
    }
}
