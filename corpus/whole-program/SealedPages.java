import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.TreeSet;
import java.util.zip.CRC32;
import java.util.zip.CheckedInputStream;
import java.util.zip.CheckedOutputStream;

/** Pages of numbers, each with a seal that says whether it is still what was written. */
public class SealedPages {
    /** Every number of the page that is not 0. */
    static final class Filled implements Iterator<Integer> {
        private final int[] page;
        private int at;

        Filled(int[] page) {
            this.page = page;
        }

        @Override
        public boolean hasNext() {
            while (at < page.length && page[at] == 0) {
                at++;
            }
            return at < page.length;
        }

        @Override
        public Integer next() {
            if (!hasNext()) {
                throw new NoSuchElementException();
            }
            return page[at++];
        }

        @Override
        public void remove() {
            throw new UnsupportedOperationException("a page keeps what it has");
        }
    }

    static Iterator<Integer> numbers(int[] page, boolean all) {
        if (all) {
            List<Integer> every = new ArrayList<>();
            for (int n : page) {
                every.add(n);
            }
            return every.iterator();
        }
        return new Filled(page);
    }

    static long write(OutputStream to, int[] page) throws IOException {
        CheckedOutputStream sealed = new CheckedOutputStream(to, new CRC32());
        DataOutputStream out = new DataOutputStream(sealed);
        out.writeShort(page.length);
        for (int n : page) {
            out.writeInt(n);
        }
        out.flush();
        long seal = sealed.getChecksum().getValue();
        out.writeInt((int) seal);
        return seal;
    }

    static int[] read(InputStream from) throws IOException {
        CheckedInputStream sealed = new CheckedInputStream(from, new CRC32());
        DataInputStream in = new DataInputStream(sealed);
        int[] page = new int[in.readUnsignedShort()];
        for (int i = 0; i < page.length; i++) {
            page[i] = in.readInt();
        }
        int seal = (int) sealed.getChecksum().getValue();
        if (in.readInt() != seal) {
            throw new IOException("the seal is broken: " + Integer.toHexString(seal));
        }
        return page;
    }

    static int sum(Iterator<Integer> numbers) {
        int sum = 0;
        while (numbers.hasNext()) {
            sum = sum * 31 + numbers.next();
        }
        return sum;
    }

    public static void main(String[] args) throws IOException {
        int[][] pages = {{3, 0, 7, 0, 0, 12}, {}, {-1, 1 << 20}};
        ByteArrayOutputStream book = new ByteArrayOutputStream();
        for (int[] page : pages) {
            System.out.println(Long.toHexString(write(book, page)));
        }
        byte[] bytes = book.toByteArray();
        InputStream from = new ByteArrayInputStream(bytes);
        TreeSet<Integer> seen = new TreeSet<>();
        for (int i = 0; i < pages.length; i++) {
            int[] page = read(from);
            System.out.println(page.length + " " + sum(numbers(page, true)) + " " + sum(numbers(page, false)));
            numbers(page, false).forEachRemaining(seen::add);
        }
        StringBuilder down = new StringBuilder();
        for (Iterator<Integer> it = seen.descendingIterator(); it.hasNext(); ) {
            down.append(it.next()).append(it.hasNext() ? " > " : "");
        }
        System.out.println(down);
        bytes[5] ^= 4;
        try {
            read(new ByteArrayInputStream(bytes));
        } catch (IOException e) {
            System.out.println(e.getMessage());
        }
    }
}
