/** Parts of texts that are compared where they stand, and what the JVM is not told. */
public class PartsOfLines {
    static boolean word(String line, int at, String word) {
        return line.regionMatches(true, at, word, 0, word.length());
    }
    static int find(String line, String part, boolean loose) {
        for (int i = 0; i <= line.length(); i++) if (line.regionMatches(loose, i, part, 1, part.length() - 1)) return i;
        return -1;
    }
    static String mode() { return System.getProperty("parts.mode", "plain"); }
    public static void main(String[] args) {
        String line = "The quick brown fox";
        System.out.println(word(line, 4, "QUICK") + " " + word(line, 5, "quick") + " " + word(line, 17, "xxxx") + word(line, -1, "The"));
        System.out.println(line.regionMatches(4, "quick", 0, 5) + " " + find(line, "xBROWN", true) + find(line, "xBROWN", false) + find(line, "a", true));
        System.out.println(mode() + System.getProperty("parts.other") + System.getProperty("file.separator") + System.getProperty("line.separator").length());
        for (int code : new int[] {-1, 65, 0x10FFFF, 0x110000}) System.out.print(Character.isValidCodePoint(code) + " ");
        int count = line.codePointCount(4, 9);
        StringBuilder out = new StringBuilder(line);
        System.out.println(count + " " + (char) line.codePointBefore(4 + count) + out.codePointCount(0, out.length()) + line.offsetByCodePoints(2, 3));
    }
}
