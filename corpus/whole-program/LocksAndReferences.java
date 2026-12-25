import java.lang.ref.SoftReference;
import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.locks.Lock;
import java.util.concurrent.locks.ReentrantLock;
import java.util.concurrent.locks.ReentrantReadWriteLock;

/** Locks that one thread takes, and references that keep what they point to until they are cleared. */
public class LocksAndReferences {
    static final class Counter {
        private final Lock lock = new ReentrantLock();
        private int count;

        int next() {
            lock.lock();
            try {
                count++;
                return count;
            } finally {
                lock.unlock();
            }
        }
    }

    static final class Table {
        private final ReentrantReadWriteLock lock = new ReentrantReadWriteLock();
        private final List<String> rows = new ArrayList<>();

        void add(String row) {
            lock.writeLock().lock();
            try {
                rows.add(row);
            } finally {
                lock.writeLock().unlock();
            }
        }

        String all() {
            lock.readLock().lock();
            try {
                return String.join("+", rows);
            } finally {
                lock.readLock().unlock();
            }
        }
    }

    static final class Words {
        private SoftReference<List<String>> kept;
        private int made;

        List<String> get() {
            List<String> words = kept == null ? null : kept.get();
            if (words == null) {
                words = List.of("made", "" + ++made);
                kept = new SoftReference<>(words);
            }
            return words;
        }

        void drop() {
            kept.clear();
        }
    }

    public static void main(String[] args) {
        Counter counter = new Counter();
        System.out.println(counter.next() + counter.next() + counter.next());

        ReentrantLock guard = new ReentrantLock();
        System.out.println(guard.isLocked() + " " + guard.tryLock() + " " + guard.isHeldByCurrentThread());
        guard.unlock();
        System.out.println(guard.isLocked());

        Table table = new Table();
        table.add("one");
        table.add("two");
        System.out.println(table.all());

        Words words = new Words();
        System.out.println(words.get() + " " + words.get());
        words.drop();
        System.out.println(words.get() + " " + words.made);

        String name = "kept";
        WeakReference<String> weak = new WeakReference<>(name);
        System.out.println(weak.get() + " " + name);
    }
}
