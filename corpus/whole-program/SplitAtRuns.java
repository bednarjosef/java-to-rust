import java.util.Arrays;

/** Texts that start or end with what separates their parts, or have several of it in a row. */
public class SplitAtRuns {
    static String shown(String[] parts) {
        return parts.length + Arrays.toString(parts);
    }

    static int words(String text) {
        int n = 0;
        for (String word : text.toLowerCase().split("[^a-z]+")) {
            if (!word.isEmpty()) {
                n++;
            }
        }
        return n;
    }

    public static void main(String[] args) {
        for (String path : new String[] {"/usr//lib/jvm/", "a/b", "///", "", "/", "x//"}) {
            System.out.println(shown(path.split("/+")) + " " + shown(path.split("/+", -1)) + " " + shown(path.split("/+", 2)) + " "
                    + shown(path.split("/", -1)));
        }
        System.out.println(shown(",;a,,b;".split("[,;]+")) + " " + "/usr/lib".split("/+")[1] + " " + words("...The end, of it."));
        System.out.println(shown("  one  two ".trim().split(" +")) + " " + shown("12a3b".split("[0-9]+")));
    }
}
