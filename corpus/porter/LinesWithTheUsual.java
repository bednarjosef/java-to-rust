/** A method of a class without objects, which most calls give the same things. */
public class LinesWithTheUsual {
    static class Lines {
        static final int PLAIN = 0;

        static String line(String text, int width, char fill, int style, boolean right, String end) {
            StringBuilder sb = new StringBuilder();
            int left = width - text.length();
            if (right) {
                for (int i = 0; i < left; i++) sb.append(fill);
            }
            sb.append(style == PLAIN ? text : text.toUpperCase());
            if (!right) {
                for (int i = 0; i < left; i++) sb.append(fill);
            }
            return end == null ? sb.toString() : sb.append(end).toString();
        }
    }

    static void bill(String[] names, int[] prices) {
        System.out.println(Lines.line("Bill", 12, '=', 1, false, "|"));
        for (int i = 0; i < names.length; i++) {
            System.out.println(Lines.line(names[i], 8, ' ', Lines.PLAIN, false, null)
                    + Lines.line(String.valueOf(prices[i]), 4, ' ', Lines.PLAIN, true, null));
        }
    }

    public static void main(String[] args) {
        bill(new String[] {"Tea", "Bread", "Plums"}, new int[] {250, 90, 1200});
        System.out.println(Lines.line("a", 3, ' ', Lines.PLAIN, false, null) + "b");
        System.out.println(Lines.line("long one", 3, ' ', Lines.PLAIN, false, null) + "b");
        System.out.println(Lines.line("open", 9, ' ', Lines.PLAIN, false, null) + ">");
        System.out.println(Lines.line("shut", 9, ' ', Lines.PLAIN, false, null) + ">");
        System.out.println(Lines.line("dots", 9, '.', Lines.PLAIN, false, null) + ">");
        System.out.println(Lines.line("", 2, ' ', Lines.PLAIN, false, null) + "end");
    }
}
