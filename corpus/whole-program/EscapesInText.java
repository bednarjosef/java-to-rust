/** Texts whose escapes and margins are only known when the program runs. */
public class EscapesInText {
    static String shown(String s) {
        return "[" + s.replace("\n", "|").replace("\t", ">") + "]";
    }

    public static void main(String[] args) {
        String margin = " ".repeat(4 + args.length);
        String block = margin + "one  \n" + margin + "  two\n\n" + margin + "three";
        System.out.println(shown(block.stripIndent()));
        System.out.println(shown((block + "\n  ").stripIndent()));
        System.out.println(shown("".stripIndent()));
        String escaped = "a\\tb\\n\\\"c\\\" \\101\\60 \\s.\\\nend";
        System.out.println(shown(escaped.translateEscapes()));
        try {
            System.out.println("\\q".translateEscapes());
        } catch (IllegalArgumentException e) {
            System.out.println("not an escape");
        }
    }
}
