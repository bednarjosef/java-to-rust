import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class EitherText {
    static final class Tag {
        String name;
        String normal;
        String space;

        Tag(String name, String normal, String space) {
            this.name = name;
            this.normal = normal;
            this.space = space;
        }

        String id() {
            return space == null || space.isEmpty() ? null : space + ":" + normal;
        }
    }

    static final class Tags {
        private final Map<String, Tag> known = new HashMap<>();
        private int asked;

        Tag of(String name, String space, boolean keeps) {
            asked++;
            String normal = name.trim().toLowerCase();
            String called = keeps ? name : normal;
            Tag tag = known.get(called);
            if (tag == null) {
                tag = new Tag(called, normal, space);
                known.put(called, tag);
            }
            return tag;
        }

        Tag maybe(String name, boolean keeps) {
            if (name == null) {
                return null;
            }
            String normal = name.toLowerCase();
            String called = keeps ? name : normal;
            return known.get(called);
        }

        int longest(Tag tag, boolean web) {
            String name = web ? tag.normal : tag.name;
            return name == null ? 0 : name.length();
        }

        boolean is(Tag tag, String id) {
            return id.equals(tag.id());
        }
    }

    interface Test {
        boolean holds(Tag tag);
    }

    record WithId(String id) implements Test {
        public boolean holds(Tag tag) {
            return id.equals(tag.id());
        }
    }

    record WithName(String name, boolean web) implements Test {
        public boolean holds(Tag tag) {
            return name.equals(web ? tag.normal : tag.name);
        }
    }

    record Both(Test one, Test other) implements Test {
        public boolean holds(Tag tag) {
            return one.holds(tag) && other.holds(tag);
        }
    }

    static String given(String[] args) {
        return args.length > 3 ? args[3] : null;
    }

    public static void main(String[] args) {
        Tags tags = new Tags();
        List<Tag> all = new ArrayList<>();
        for (String name : new String[] {"Body", "body ", "P", "p"}) {
            all.add(tags.of(name, name.length() > 1 ? "web" : null, name.length() % 2 == 1));
        }
        all.get(0).name = args.length > 5 ? null : "Body";
        for (Tag tag : all) {
            System.out.println(tag.name + " " + tag.normal + " " + tags.longest(tag, true) + tags.longest(tag, false)
                    + " " + tags.is(tag, "web:body") + " " + tag.id());
        }
        System.out.println(tags.maybe("P", true) == all.get(2));
        System.out.println(tags.maybe("P", false) == all.get(3));
        System.out.println(tags.maybe(given(args), false) == null);
        Test test = new Both(new WithId("web:" + args.length + "body"), new WithName("Bod".concat("y"), false));
        Test other = new Both(new WithId("web:".concat("body")), new WithName("bo" + (args.length > 7 ? "x" : "dy"), true));
        for (Tag tag : all) {
            System.out.println(test.holds(tag) + " " + other.holds(tag) + " " + new WithName("P", false).holds(tag));
        }
        System.out.println(tags.asked);
    }
}
