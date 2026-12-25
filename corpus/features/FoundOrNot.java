/** What a search in a constructor finds, or that it finds nothing, goes into several of the fields. */
public class FoundOrNot {
    static final class Entry {
        final String name;
        final int length;
        final String all;

        Entry(String line) {
            String text = line.trim();
            int colon = text.indexOf(':');
            String key = colon < 0 ? text : text.substring(0, colon);
            for (int i = 0; i < key.length(); i++) {
                if (key.charAt(i) == ' ') {
                    throw new IllegalArgumentException("space in " + key);
                }
            }
            name = key;
            length = colon < 0 ? 0 : text.length() - colon - 1;
            all = text;
        }
    }

    public static void main(String[] args) {
        for (String line : new String[] {" name: Ada", "empty:", "alone ", "two words: 2"}) {
            try {
                Entry e = new Entry(line);
                System.out.println(e.name + " " + e.length + " [" + e.all + "]");
            } catch (IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
    }
}
