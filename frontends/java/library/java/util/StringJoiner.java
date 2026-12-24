package library.java.util;

/** Texts with a separator between them, a prefix before and a suffix after. */
public final class StringJoiner {
    private final String separator;
    private final String prefix;
    private final String suffix;
    private final StringBuilder text = new StringBuilder();
    private boolean any;
    private String empty = "";
    private boolean emptyGiven;

    public StringJoiner(CharSequence separator) {
        this(separator, "", "");
    }

    public StringJoiner(CharSequence separator, CharSequence prefix, CharSequence suffix) {
        this.separator = separator.toString();
        this.prefix = prefix.toString();
        this.suffix = suffix.toString();
    }

    public StringJoiner add(CharSequence part) {
        if (any) {
            text.append(separator);
        }
        any = true;
        text.append(part);
        return this;
    }

    public StringJoiner setEmptyValue(CharSequence value) {
        empty = value.toString();
        emptyGiven = true;
        return this;
    }

    public StringJoiner merge(StringJoiner other) {
        return other.any ? add(other.text.toString()) : this;
    }

    public int length() {
        return toString().length();
    }

    @Override
    public String toString() {
        return !any && emptyGiven ? empty : prefix + text + suffix;
    }
}
