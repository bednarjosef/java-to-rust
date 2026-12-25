import java.util.ArrayList;
import java.util.List;

/** Fields that are read of objects that are missing, where nothing takes what they hold. */
public class MissingObjectsNobodyReads {
    static class Link {
        Link next;
        String key;

        Link(String key) {
            this.key = key;
        }
    }

    static List<String> seen = new ArrayList<>();

    static Link made(int n) {
        seen.add("made " + n);
        return n > 1 ? new Link("k" + n) : null;
    }

    static Link next(Link link) {
        return link.next;
    }

    static void look(Link link) {
        Link next = link.next;
    }

    static String read(Link link) {
        String was = "";
        try {
            was = link.key;
        } catch (NullPointerException e) {
            seen.add("no link");
        }
        return was;
    }

    public static void main(String[] args) {
        try {
            next(made(args.length));
            System.out.println("there");
        } catch (NullPointerException e) {
            System.out.println("nothing after nothing");
        }
        try {
            next(null);
            System.out.println("there");
        } catch (NullPointerException e) {
            System.out.println("nothing after null");
        }
        try {
            look(null);
            System.out.println("there");
        } catch (NullPointerException e) {
            System.out.println("nothing to look at");
        }
        try {
            Link link = made(1);
            String key = link.key;
            System.out.println("there");
        } catch (NullPointerException e) {
            System.out.println("no key");
        }
        look(made(2));
        System.out.println(read(made(3)) + " " + read(null));
        System.out.println(seen);
    }
}
