package library.java.util;

import java.util.Locale;

/** Methods of {@code java.util.Locale}, which is no more than its name here: {@code en_US}. */
public final class LocaleMethods {
    private LocaleMethods() {}

    public static String getLanguage(Locale of) {
        String name = of.toString();
        int end = name.indexOf('_');
        return end < 0 ? name : name.substring(0, end);
    }

    public static String getCountry(Locale of) {
        String name = of.toString();
        int end = name.indexOf('_');
        return end < 0 ? "" : name.substring(end + 1);
    }

    public static String toLanguageTag(Locale of) {
        String name = of.toString();
        return name.isEmpty() ? "und" : name.replace('_', '-');
    }
}
