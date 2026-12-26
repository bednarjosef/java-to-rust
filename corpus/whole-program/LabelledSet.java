import java.util.ArrayList;
import java.util.EnumSet;
import java.util.HashSet;
import java.util.List;
import java.util.function.Predicate;
import java.util.stream.Collector;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class LabelledSet {
    enum Mark { NEW, SEEN, DONE }

    static class Owner {
        final String name;

        Owner(String name) {
            this.name = name;
        }

        @Override
        public String toString() {
            return name;
        }
    }

    abstract static class Label {
        final Owner owner;
        final EnumSet<Mark> marks;

        Label(Owner owner, EnumSet<Mark> marks) {
            this.owner = owner;
            this.marks = EnumSet.copyOf(marks);
        }

        Label(Label like) {
            this(like.owner, like.marks);
        }

        @Override
        public int hashCode() {
            return getClass().hashCode() ^ owner.hashCode() ^ marks.hashCode();
        }

        @Override
        public boolean equals(Object other) {
            if (other == this) {
                return true;
            }
            if (other == null || other.getClass() != getClass()) {
                return false;
            }
            Label that = (Label) other;
            return owner == that.owner && marks.equals(that.marks);
        }
    }

    static class Plain extends Label {
        Plain(Owner owner, EnumSet<Mark> marks) {
            super(owner, marks);
        }

        Plain(Label like) {
            super(like);
        }
    }

    static class Numbered extends Label {
        final int number;

        Numbered(int number, Owner owner, EnumSet<Mark> marks) {
            super(owner, marks);
            this.number = number;
        }

        Numbered(int number, Label like) {
            super(like);
            this.number = number;
        }

        @Override
        public int hashCode() {
            return super.hashCode() ^ Integer.hashCode(number);
        }

        @Override
        public boolean equals(Object other) {
            return other == this || super.equals(other) && number == ((Numbered) other).number;
        }
    }

    static class Labels<T extends Label> extends HashSet<T> {
        static <T extends Label> Labels<T> none() {
            return new Labels<>();
        }

        static <T extends Label> Collector<T, ?, Labels<T>> collector() {
            return Collectors.toCollection(Labels::new);
        }

        <L extends Label> Stream<L> take(Class<L> kind, Predicate<? super L> wanted) {
            ArrayList<L> list = stream()
                .filter(kind::isInstance)
                .map(kind::cast)
                .filter(wanted)
                .collect(Collectors.toCollection(ArrayList::new));
            removeAll(list);
            return list.stream();
        }

        Stream<Numbered> numbered(int number) {
            return take(Numbered.class, l -> l.number == number);
        }
    }

    public static void main(String[] args) {
        Owner a = new Owner("a");
        Owner b = new Owner("a");
        Labels<Label> labels = Labels.none();
        for (Owner owner : List.of(a, b, a)) {
            labels.add(new Plain(owner, EnumSet.of(Mark.NEW)));
            labels.add(new Numbered(1, owner, EnumSet.of(Mark.NEW, Mark.SEEN)));
            labels.add(new Numbered(2, owner, EnumSet.of(Mark.DONE)));
        }
        System.out.println(labels.size() + " " + labels.contains(new Numbered(2, b, EnumSet.of(Mark.DONE))));
        Labels<Plain> plain = labels.numbered(1).map(l -> new Plain(l)).collect(Labels.collector());
        System.out.println(plain.size() + " " + labels.size() + " " + plain.contains(new Plain(a, EnumSet.of(Mark.SEEN))));
        labels.addAll(plain);
        labels.take(Plain.class, l -> l.owner == a).map(l -> new Numbered(3, l)).forEach(labels::add);
        System.out.println(labels.size() + " " + labels.numbered(3).count() + " " + labels.size());
        List<String> owners = new ArrayList<>();
        for (Label label : labels) {
            owners.add(label.owner + "" + label.marks.size());
        }
        owners.sort(null);
        System.out.println(owners);
    }
}
