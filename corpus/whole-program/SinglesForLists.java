import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.List;

/** Places for collections that get lists here, and sets of one element there. */
public class SinglesForLists {
    interface Shelf {
        Collection<String> titles();

        boolean isOpen();
    }

    static class Long implements Shelf {
        final List<String> titles = new ArrayList<>();

        @Override
        public Collection<String> titles() {
            return titles;
        }

        @Override
        public boolean isOpen() {
            return titles.size() > 2;
        }
    }

    static class Only implements Shelf {
        String title;

        Only(String title) {
            this.title = title;
        }

        @Override
        public Collection<String> titles() {
            return title == null ? null : Collections.singleton(title);
        }

        @Override
        public boolean isOpen() {
            return title != null;
        }
    }

    static int letters(Collection<String> titles) {
        if (titles == null) {
            return -1;
        }
        int n = 0;
        for (String title : titles) {
            n += title.length();
        }
        return n * 10 + titles.size();
    }

    static String joined(Iterable<String> titles) {
        StringBuilder out = new StringBuilder();
        for (String title : titles) {
            out.append(title).append(';');
        }
        return out.toString();
    }

    public static void main(String[] args) {
        Long all = new Long();
        all.titles.add("dune");
        all.titles.add("ubik");
        List<Shelf> shelves = new ArrayList<>(List.of(all, new Only("emma"), new Only(null)));
        for (Shelf shelf : shelves) {
            Collection<String> titles = shelf.titles();
            System.out.println(shelf.isOpen() + " " + letters(titles) + " " + (titles == null ? "none" : titles.size() + joined(titles)));
        }
        System.out.println(letters(Collections.singleton("solaris")) + " " + letters(all.titles) + " " + joined(Collections.singleton("we")));
    }
}
