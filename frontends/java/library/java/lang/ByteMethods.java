package library.java.lang;

/** Methods of {@code java.lang.Byte}. */
public final class ByteMethods {
    private ByteMethods() {}

    /** The number that the text says in one of the ways that {@code Integer.decode} reads. */
    public static byte decode(String text) {
        int number = Integer.decode(text);
        if (number < Byte.MIN_VALUE || number > Byte.MAX_VALUE) {
            throw new NumberFormatException("Value " + number + " out of range from input " + text);
        }
        return (byte) number;
    }
}
