import java.util.List;
import java.util.Locale;

// Languages that change nothing about a text, in constants, fields and parameters.
public class LanguagesPassedAlong {
    private static final Locale PLAIN = Locale.ENGLISH;
    private final Locale own;

    LanguagesPassedAlong(Locale own) {
        this.own = own;
    }

    String low(String text) {
        return text.toLowerCase(own);
    }

    static String up(String text, Locale locale) {
        return text.toUpperCase(locale);
    }

    static String share(double part, double of, Locale locale) {
        return String.format(locale, "%.1f%%", 100 * part / of);
    }

    public static void main(String[] args) {
        System.out.println(new LanguagesPassedAlong(Locale.UK).low("QUIET") + " " + up("loud", PLAIN));
        System.out.println(share(1, 8, Locale.ROOT) + " " + share(args.length + 2, 3, Locale.getDefault()));
        System.out.printf(PLAIN, "%05d|%s%n", 42, "x");
        Locale here = args.length > 0 ? Locale.US : Locale.UK;
        for (Locale l : List.of(Locale.US, Locale.UK, Locale.ENGLISH, Locale.ROOT)) {
            System.out.println("[" + l + "] " + l.getLanguage() + "," + l.getCountry() + "," + l.toLanguageTag() + " "
                    + l.equals(here));
        }
    }
}
