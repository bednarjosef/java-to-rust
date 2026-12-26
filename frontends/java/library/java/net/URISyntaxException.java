package library.java.net;

/** What is wrong with a text that is no address, and where. */
public class URISyntaxException extends Exception {
    private final String input;
    private final int index;

    public URISyntaxException(String input, String reason, int index) {
        super(reason + (index < 0 ? "" : " at index " + index) + ": " + input);
        this.input = input;
        this.index = index;
    }

    public URISyntaxException(String input, String reason) {
        this(input, reason, -1);
    }

    public String getInput() {
        return input;
    }

    public int getIndex() {
        return index;
    }
}
