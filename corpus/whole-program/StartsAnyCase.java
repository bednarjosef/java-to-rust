import java.util.List;

/** Texts that start or end with a word in letters of any size. */
public class StartsAnyCase {
    static String kind(String link) {
        if (link.regionMatches(true, 0, "http://", 0, 7) || link.regionMatches(true, 0, "https://", 0, 8)) {
            return "web";
        }
        if (link.length() >= 5 && link.substring(0, 5).equalsIgnoreCase("file:")) {
            return "file";
        }
        if (link.regionMatches(false, 0, "x-", 0, 2)) {
            return "other";
        }
        if (link.length() > 3 && link.substring(0, 4).equals("tel:")) {
            return "phone";
        }
        if (link.length() >= 4 && link.substring(link.length() - 4).equalsIgnoreCase(".org")) {
            return "site";
        }
        return "none";
    }

    public static void main(String[] args) {
        for (String link : List.of("HTTP://a", "https://b", "File:/x", "x-y", "tel:12", "éééé", "aéé", "wiki.ORG", "")) {
            System.out.println(link + ": " + kind(link));
        }
    }
}
