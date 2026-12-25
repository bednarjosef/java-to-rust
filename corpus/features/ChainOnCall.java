/** Text added to a builder that a call gives. */
public class ChainOnCall {
    static int calls;
    static StringBuilder made(String start) {
        calls++;
        return new StringBuilder(start);
    }
    static final class Box {
        final StringBuilder text = new StringBuilder();
        int asked;
        StringBuilder text() {
            asked++;
            text.append(asked);
            return text;
        }
    }
    static int len(StringBuilder b) { return b.length(); }
    public static void main(String[] args) {
        System.out.println(made("a").append("b").append(1));
        System.out.println(len(made("a").append("b").append(1)) + " " + calls);
        Box b = new Box();
        b.text().append("x").append('y');
        System.out.println(b.text().append("x"));
        System.out.println(len(b.text().append("x")));
    }
}
