// The number that compareTo gives for texts: how far their first different characters are apart, or how
// much longer one of them is. Some callers only ask for its sign.
public class ComparedByHowFar {
    static int apart(String a, String b) {
        return a.compareTo(b);
    }

    static int half(String a, String b) {
        return a.compareTo(b) / 2;
    }

    static String order(String a, String b) {
        int c = a.compareTo(b);
        return c < 0 ? a + " before " + b : c == 0 ? "the same" : b + " before " + a;
    }

    public static void main(String[] args) {
        String word = args.length > 0 ? args[0] : "pear";
        System.out.println("apple".compareTo("cherry") + " " + apart(word, "apple") + " " + apart(word, "pearls"));
        System.out.println(half(word, "apple") + " " + apart(word, "") + " " + apart(word, word));
        System.out.println(word.compareToIgnoreCase("APPLE") + " " + word.compareToIgnoreCase("Pear"));
        System.out.println(order(word, "plum") + ", " + order(word, "apple") + ", " + order(word, "pear"));
        System.out.println(Integer.compare(3, 9) + " " + Boolean.compare(true, false) + " " + Character.compare('a', 'd'));
    }
}
