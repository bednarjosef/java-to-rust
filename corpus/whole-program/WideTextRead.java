import java.util.ArrayList;
import java.util.List;

/** A reader of a text that is not all ASCII, by a position that it keeps in a field. */
public class WideTextRead {
    private final String text;
    private int at;

    WideTextRead(String text) {
        this.text = text;
    }

    private boolean more() {
        return at < text.length();
    }

    private void skip() {
        while (more() && Character.isWhitespace(text.charAt(at))) {
            at++;
        }
    }

    List<String> words() {
        List<String> out = new ArrayList<>();
        skip();
        while (more()) {
            char c = text.charAt(at);
            if (c == '"') {
                out.add(quoted());
            } else if (Character.isLetter(c)) {
                int from = at;
                while (more() && Character.isLetter(text.charAt(at))) {
                    at++;
                }
                out.add(text.substring(from, at));
            } else if (text.startsWith("->", at)) {
                out.add("arrow");
                at += 2;
            } else {
                out.add("'" + c + "'");
                at++;
            }
            skip();
        }
        return out;
    }

    private String quoted() {
        StringBuilder out = new StringBuilder("\"");
        at++;
        while (text.charAt(at) != '"') {
            if (text.charAt(at) == '\\') {
                at++;
            }
            out.append(text.charAt(at++));
        }
        at++;
        return out.append('"').toString();
    }

    public static void main(String[] args) {
        System.out.println(new WideTextRead("größe -> \"für \\\"alle\\\" ½\" + naïve").words());
        System.out.println(new WideTextRead("  été->hiver ").words());
        System.out.println(new WideTextRead("").words());
    }
}
