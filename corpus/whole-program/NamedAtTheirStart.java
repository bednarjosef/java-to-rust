import java.util.LinkedHashMap;
import java.util.Map;

/** The constants of an enum enter themselves in a map of the class around, which only they look at. */
public class NamedAtTheirStart {
    static class Notes {
        private static final Map<String, Kind> KINDS = new LinkedHashMap<>();

        enum Kind {
            LOW("l", "low"),
            HIGH("h", "high", "loud"),
            NONE;

            private final int names;

            Kind(String... names) {
                this.names = names.length;
                for (String name : names) {
                    KINDS.put(name, this);
                }
            }

            static Kind named(String name) {
                return KINDS.getOrDefault(name, NONE);
            }

            static int known() {
                return KINDS.size();
            }
        }

        private final Kind kind;

        Notes(String name) {
            this.kind = Kind.named(name);
        }

        @Override
        public String toString() {
            return kind + "/" + kind.names;
        }
    }

    public static void main(String[] args) {
        for (String name : new String[] {"low", "loud", "l", "quiet"}) {
            System.out.println(new Notes(name));
        }
        System.out.println(Notes.Kind.known() + " " + Notes.Kind.LOW.ordinal());
    }
}
