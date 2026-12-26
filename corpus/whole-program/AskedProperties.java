import java.util.List;

/** Properties of the machine that a program asks for by names that it computes or is given. */
public class AskedProperties {
    private static String known(String name) {
        try {
            return System.getProperty(name);
        } catch (SecurityException e) {
            System.err.println("may not ask for " + name);
            return null;
        }
    }

    private static String or(String name, String other) {
        String value = known(name);
        return value == null || value.isEmpty() ? other : value;
    }

    public static void main(String[] args) {
        for (String part : List.of("file", "path", "line", "word")) {
            String separator = known(part + ".separator");
            System.out.println(part + " " + (separator == null ? "none" : separator.replace("\n", "end")));
        }
        System.out.println(or("asked.color", "plain") + " " + System.getProperty("asked." + args.length, "zero"));
        System.out.println(known("user.dir").equals(System.getProperty("user.dir")));
    }
}
