package library.java.lang;

/** Methods of {@code java.lang.Short}. */
public final class ShortMethods {
    private ShortMethods() {}

    /** The number that the text says in one of the ways that {@code Integer.decode} reads. */
    public static short decode(String text) {
        int number = Integer.decode(text);
        if (number < Short.MIN_VALUE || number > Short.MAX_VALUE) {
            throw new NumberFormatException("Value " + number + " out of range from input " + text);
        }
        return (short) number;
    }
}
