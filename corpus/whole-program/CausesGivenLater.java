import java.io.IOException;

/** Exceptions that get their cause after they were made. */
public class CausesGivenLater {
    static int half(String text) throws IOException {
        try {
            int n = Integer.parseInt(text);
            if (n % 2 != 0) {
                throw (ArithmeticException) new ArithmeticException(n + " is odd").initCause(new IllegalStateException("no half"));
            }
            return n / 2;
        } catch (NumberFormatException e) {
            IOException broken = new IOException("not a number: " + text);
            broken.initCause(e);
            throw broken;
        }
    }

    public static void main(String[] args) {
        for (String text : new String[] {"8", "x", "7", ""}) {
            try {
                System.out.println(half(text));
            } catch (IOException | ArithmeticException e) {
                System.out.println(e.getMessage() + " / " + e.getCause().getMessage());
            }
        }
    }
}
