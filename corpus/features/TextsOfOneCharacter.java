/** Characters that are made texts of, to look for them in others. */
public class TextsOfOneCharacter {
    static String once(String text) {
        String seen = "";
        for (char c : text.toCharArray()) {
            if (!seen.contains(String.valueOf(c))) {
                seen += c;
            }
        }
        return seen;
    }

    static int ends(String text, char last) {
        return text.endsWith("" + last) ? text.lastIndexOf(Character.toString(last)) : -1;
    }

    static String without(String text, char gone) {
        return text.replace(String.valueOf(gone), "");
    }

    public static void main(String[] args) {
        System.out.println(once("mississippi") + " " + once(""));
        System.out.println(ends("banana", 'a') + " " + ends("banana", 'n'));
        System.out.println(without("banana", 'a') + " " + "banana".startsWith("b" + ""));
    }
}
