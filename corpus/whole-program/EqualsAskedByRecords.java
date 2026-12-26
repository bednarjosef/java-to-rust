import java.util.*;

/** Records whose parts say themselves what is equal, and are asked only by the records. */
public class EqualsAskedByRecords {
    static class Name {
        final String text;

        Name(String text) {
            this.text = text;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Name n && n.text.equalsIgnoreCase(text);
        }

        @Override
        public int hashCode() {
            return text.toLowerCase().hashCode();
        }
    }

    record Both(Name first, Name second) {}

    public static void main(String[] args) {
        List<Both> seen = new ArrayList<>();
        for (String s : "ada-Bob BOB-cid Ada-bob cid-bob bob-CID".split(" ")) {
            String[] parts = s.split("-");
            Both both = new Both(new Name(parts[0]), new Name(parts[1]));
            if (!seen.contains(both)) {
                seen.add(both);
            }
        }
        System.out.println(seen.size() + " " + new Both(new Name("x"), new Name("Y")).equals(new Both(new Name("X"), new Name("y"))));
    }
}
