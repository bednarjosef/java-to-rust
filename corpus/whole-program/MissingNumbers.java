/** Numbers from texts that may not be there: no text is no number, like one that is wrong. */
import java.util.*;
public class MissingNumbers {
    static int number(Map<String, String> settings, String key) {
        try {
            return Integer.parseInt(settings.get(key));
        } catch (NumberFormatException e) {
            return -1;
        }
    }
    static int told(Map<String, String> settings, String key) {
        try {
            int n = Integer.parseInt(settings.get(key));
            return n * 2;
        } catch (NumberFormatException e) {
            System.out.println("bad " + key + ": " + e.getMessage());
        }
        return 0;
    }
    static long either(Map<String, String> settings, String key) {
        long n = 10;
        try {
            n = Long.parseLong(settings.get(key));
        } catch (Exception e) {
            // It stays what it is.
        }
        return n;
    }
    public static void main(String[] args) {
        Map<String, String> settings = new HashMap<>();
        settings.put("a", "12");
        settings.put("b", "x");
        for (String k : new String[] {"a", "b", "c"}) {
            System.out.println(number(settings, k) + " " + told(settings, k) + " " + either(settings, k));
        }
    }
}
