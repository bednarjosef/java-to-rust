import com.sun.tools.javac.code.Symbol.ClassSymbol;
import com.sun.tools.javac.code.Symbol.MethodSymbol;
import com.sun.tools.javac.code.Type;
import com.sun.tools.javac.code.TypeTag;
import java.util.*;

/**
 * What the JDK's classes and methods mean in Core: the types that its classes are, and the
 * operation that each method is. This table is the whole of the front end's knowledge of the JDK.
 */
final class JavaOps {
    /** Library interfaces that a class of the program may implement; the class is then called like any other. */
    static final Set<String> USER_IMPLEMENTED = Set.of("java.util.Iterator", "java.lang.Iterable",
            "java.lang.AutoCloseable", "java.io.Closeable", "java.io.Flushable", "java.lang.Runnable");

    /** Core's names of the failures its operations raise, and Java's exceptions for them. */
    static final Map<String, String> FAILURES = new TreeMap<>(Map.ofEntries(
            Map.entry("Index", "java.lang.IndexOutOfBoundsException"),
            Map.entry("ArrayIndex", "java.lang.ArrayIndexOutOfBoundsException"),
            Map.entry("TextIndex", "java.lang.StringIndexOutOfBoundsException"),
            Map.entry("Null", "java.lang.NullPointerException"),
            Map.entry("Size", "java.lang.NegativeArraySizeException"),
            Map.entry("Arithmetic", "java.lang.ArithmeticException"),
            Map.entry("Cast", "java.lang.ClassCastException"),
            Map.entry("Number", "java.lang.NumberFormatException"),
            Map.entry("Argument", "java.lang.IllegalArgumentException"),
            Map.entry("Pattern", "java.util.regex.PatternSyntaxException"),
            Map.entry("State", "java.lang.IllegalStateException"),
            Map.entry("Missing", "java.util.NoSuchElementException"),
            Map.entry("Io", "java.io.IOException"),
            Map.entry("Mismatch", "java.util.InputMismatchException"),
            Map.entry("Unsupported", "java.lang.UnsupportedOperationException")));

    /** The arguments that the library's code needs at once, by the operation and their place: it fails if one is missing. */
    static final Set<String> NEEDED_ARGUMENTS = Set.of("str.concat 1", "str.contains 1", "str.replace 1", "str.replace 2",
            "str.starts_with 1", "str.ends_with 1", "str.split 1", "str.index_of 1", "str.last_index_of 1", "array.copy_of 0",
            "array.copy_range 0", "array.fill 0", "array.fill_range 0", "array.sort 0", "array.sort_by 0", "array.sort_range 0",
            "array.copy 0", "array.copy 2", "exc.add_suppressed 1", "enum.value_of 0");

    /** What Java calls the classes of plain values. */
    static final Map<String, String> NAMES = new TreeMap<>(Map.of(
            "Bool", "java.lang.Boolean", "Char", "java.lang.Character", "I8", "java.lang.Byte", "I16", "java.lang.Short",
            "I32", "java.lang.Integer", "I64", "java.lang.Long", "F32", "java.lang.Float", "F64", "java.lang.Double",
            "Str", "java.lang.String"));

    static {
        Map.of("Bool", "Z", "Char", "C", "I8", "B", "I16", "S", "I32", "I", "I64", "J", "F32", "F", "F64", "D", "Str", "Ljava.lang.String;")
                .forEach((of, name) -> NAMES.put("Array(" + of + ")", "[" + name));
        NAMES.putAll(Map.of("Opt", "java.util.Optional", "Opt(I32)", "java.util.OptionalInt", "Opt(I64)", "java.util.OptionalLong",
                "Opt(F64)", "java.util.OptionalDouble"));
    }

    /**
     * Classes whose objects hold nothing that the program asks for: they only have the methods that
     * read and write documents.
     */
    static final Set<String> TOOLS = Set.of("com.fasterxml.jackson.databind.ObjectMapper",
            "com.fasterxml.jackson.databind.json.JsonMapper", "com.fasterxml.jackson.databind.ObjectWriter",
            "com.fasterxml.jackson.databind.ObjectReader");

    private static final Map<String, String> TYPES = new HashMap<>();
    private static final Map<String, String> OPS = new HashMap<>();

    /** Core's name for a library class, or null: {@code List}, {@code Map}, ... */
    static String type(String name) {
        return TYPES.get(name);
    }

    private static void types(String core, String... names) {
        for (String n : names) {
            TYPES.put(n, core);
        }
    }

    /**
     * {@code methods}: {@code name/arity=operation} separated by blanks, for each of the classes. The arity
     * {@code 1i} is for a number and {@code 1s} for a text; {@code +1} gives the operation a one as well.
     */
    private static void ops(String owners, String methods) {
        for (String owner : owners.split(" ")) {
            for (String m : methods.trim().split("\\s+")) {
                int eq = m.indexOf('=');
                OPS.put(owner + "." + m.substring(0, eq), m.substring(eq + 1));
            }
        }
    }

    /** What a collector says of itself, which is for streams that several threads go through. */
    static final String CHARACTERISTICS = "java.util.stream.Collector.Characteristics";

    static {
        types("List", "java.util.List", "java.util.ArrayList", "java.util.Collection", "java.util.AbstractList",
                "java.lang.Iterable", "java.util.SequencedCollection", "java.util.RandomAccess", "java.util.Stack", "java.util.Vector",
                "java.util.concurrent.CopyOnWriteArrayList");
        types("Deque", "java.util.Deque", "java.util.ArrayDeque", "java.util.Queue", "java.util.PriorityQueue",
                "java.util.LinkedList", "java.util.concurrent.ConcurrentLinkedQueue", "java.util.concurrent.ConcurrentLinkedDeque");
        types("Map", "java.util.Map", "java.util.HashMap", "java.util.LinkedHashMap", "java.util.TreeMap",
                "java.util.SortedMap", "java.util.NavigableMap", "java.util.EnumMap", "java.util.AbstractMap",
                "java.util.concurrent.ConcurrentHashMap", "java.util.SequencedMap", "java.util.IdentityHashMap",
                "java.util.concurrent.ConcurrentMap", "java.util.concurrent.ConcurrentNavigableMap", "java.util.concurrent.ConcurrentSkipListMap",
                "java.util.Hashtable", "java.util.WeakHashMap");
        types("Set", "java.util.Set", "java.util.HashSet", "java.util.LinkedHashSet", "java.util.TreeSet",
                "java.util.SortedSet", "java.util.NavigableSet", "java.util.EnumSet", "java.util.SequencedSet",
                "java.util.concurrent.CopyOnWriteArraySet", "java.util.concurrent.ConcurrentSkipListSet");
        types("Entry", "java.util.Map.Entry", "java.util.AbstractMap.SimpleEntry",
                "java.util.AbstractMap.SimpleImmutableEntry");
        types("Opt", "java.util.Optional");
        // What runs beside the rest, and gives something in the end; and what runs such work.
        types("Task", "java.lang.Thread", "java.util.concurrent.Future", "java.util.concurrent.CompletableFuture");
        types("Lib:Pool", "java.util.concurrent.Executor", "java.util.concurrent.ExecutorService", "java.util.concurrent.ForkJoinPool");
        types("Lib:AtomicI32", "java.util.concurrent.atomic.AtomicInteger");
        types("Lib:AtomicI64", "java.util.concurrent.atomic.AtomicLong");
        types("Lib:AtomicBool", "java.util.concurrent.atomic.AtomicBoolean");
        types("Iter", "java.util.Iterator", "java.util.ListIterator", "java.util.Enumeration");
        types("Stream", "java.util.stream.Stream");
        types("Collector", "java.util.stream.Collector");
        types("Builder", "java.lang.StringBuilder", "java.lang.StringBuffer", "java.lang.Appendable");
        types("Str", "java.lang.String", "java.lang.CharSequence");
        types("Any", "java.lang.Object", "java.io.Serializable", "java.lang.Record", "java.lang.Number",
                "java.lang.Comparable", "java.lang.Class", "java.lang.Enum");
        types("Random", "java.util.Random", "java.util.random.RandomGenerator");
        types("Lib:Path", "java.nio.file.Path", "java.io.File");
        types("List", "java.nio.file.DirectoryStream");
        types("Lib:Json", "com.fasterxml.jackson.databind.node.TextNode", "com.fasterxml.jackson.databind.node.IntNode",
                "com.fasterxml.jackson.databind.node.LongNode", "com.fasterxml.jackson.databind.node.DoubleNode",
                "com.fasterxml.jackson.databind.node.BooleanNode", "com.fasterxml.jackson.databind.JsonNode", "com.fasterxml.jackson.core.TreeNode",
                "com.fasterxml.jackson.databind.node.ObjectNode", "com.fasterxml.jackson.databind.node.ArrayNode");
        types("Str", "com.fasterxml.jackson.databind.node.JsonNodeType", CHARACTERISTICS);
        // Options that the operations do without, and what only leads to an operation.
        types("Any", "java.nio.file.LinkOption", "java.nio.file.OpenOption", "java.nio.file.attribute.FileAttribute",
                "java.nio.file.CopyOption");
        // An encoding is its name.
        types("Str", "java.nio.charset.Charset");
        // So is what makes digests, for the class here that collects the bytes.
        types("Str", "java.security.MessageDigest");
        ops("java.security.MessageDigest", "getInstance/1=same_value getAlgorithm/0=same_value getDigestLength/0=digest.size digest/1=digest.of");
        // A language is its name, too.
        types("Str", "java.util.Locale");
        ops("java.util.Locale", "toString/0=same_value equals/1=equals hashCode/0=hash");
        ops("java.lang.runtime.ExactConversionsSupport", """
            isIntToByteExact/1=int.fits_i8 isIntToShortExact/1=int.fits_i16 isIntToCharExact/1=int.fits_u16
            isLongToByteExact/1=int.fits_i8 isLongToShortExact/1=int.fits_i16 isLongToCharExact/1=int.fits_u16
            isLongToIntExact/1=int.fits_i32""");
        ops("java.nio.charset.UnsupportedCharsetException java.nio.charset.IllegalCharsetNameException", "getCharsetName/0=exc.message");
        ops("java.nio.charset.Charset", "name/0=same_value displayName/0=same_value toString/0=same_value equals/1=equals");
        TOOLS.forEach(t -> types("Any", t));
        types("Input", "java.util.Scanner", "java.io.BufferedReader");
        // What a program reads that is not its input is a text.
        types("Str", "java.io.InputStream", "java.io.Reader", "java.io.InputStreamReader", "java.io.FileReader",
                "java.io.FileInputStream", "java.io.StringReader");
        ops("java.io.InputStream", "readAllBytes/0=str.bytes");
        types("Lib:Big", "java.math.BigInteger");
        types("Lib:Uuid", "java.util.UUID");
        types("Lib:Pattern", "java.util.regex.Pattern");
        types("Lib:Matcher", "java.util.regex.Matcher");
        types("Lib:Captures", "java.util.regex.MatchResult");
        types("OptInt", "java.util.OptionalInt");
        types("OptDouble", "java.util.OptionalDouble");
        types("OptLong", "java.util.OptionalLong");
        types("IntStream", "java.util.stream.IntStream");
        types("LongStream", "java.util.stream.LongStream");
        types("DoubleStream", "java.util.stream.DoubleStream");

        ops("java.lang.String java.lang.CharSequence", """
            length/0=str.len charAt/1=str.char_at isEmpty/0=str.is_empty isBlank/0=str.is_blank
            substring/2=str.sub substring/1=str.sub_from subSequence/2=str.sub indexOf/1=str.index_of
            indexOf/2=str.index_of_from lastIndexOf/1=str.last_index_of
            lastIndexOf/2=str.last_index_of_from contains/1=str.contains
            startsWith/1=str.starts_with endsWith/1=str.ends_with toUpperCase/0=str.upper toLowerCase/0=str.lower
            toUpperCase/1=str.upper toLowerCase/1=str.lower trim/0=str.trim strip/0=str.strip repeat/1=str.repeat
            replace/2=str.replace split/1=str.split toCharArray/0=str.chars join/v=str.join join/2=str.join
            format/v=str.format formatted/v=str.format valueOf/1=text equalsIgnoreCase/1=str.equals_ignore_case
            compareTo/1=compare chars/0=str.units concat/1=str.concat intern/0=str.same replaceAll/2=str.replace_all
            lines/0=str.lines copyValueOf/1=text startsWith/2=str.starts_with_from split/2=str.split_limit matches/1=str.matches
            getBytes/0=str.bytes getBytes/1=str.bytes stripLeading/0=str.trim_start stripTrailing/0=str.trim_end
            replaceFirst/2=str.replace_first compareToIgnoreCase/1=str.compare_ignore_case contentEquals/1=equals
            codePoints/0=str.units codePointAt/1=str.char_at""");
        ops("java.lang.Object java.lang.Enum java.lang.Record", """
            toString/0=text equals/1=equals hashCode/0=hash
            wait/0=monitor.wait wait/1=monitor.wait notify/0=monitor.notify notifyAll/0=monitor.notify_all""");
        ops("java.lang.Enum", "ordinal/0=enum.ordinal name/0=enum.name compareTo/1=compare");
        ops("java.lang.Comparable", "compareTo/1=compare");
        ops("java.util.Objects", """
            equals/2=equals deepEquals/2=array.equals hash/v=hash_all hashCode/1=hash toString/1=text requireNonNull/1=non_null
            requireNonNull/2=non_null isNull/1=is_null nonNull/1=non_null_test""");
        ops("java.lang.Character", """
            isDigit/1=char.is_digit isLetter/1=char.is_letter isLetterOrDigit/1=char.is_letter_or_digit
            isWhitespace/1=char.is_space isUpperCase/1=char.is_upper isLowerCase/1=char.is_lower
            toUpperCase/1=char.upper toLowerCase/1=char.lower getNumericValue/1=char.number toString/1=text
            valueOf/1=same_value compare/2=compare charValue/0=same_value isAlphabetic/1=char.is_letter hashCode/1=hash
            codePointAt/2=str.char_at toChars/1=char.alone isSpaceChar/1=char.is_blank
            isJavaIdentifierStart/1=char.starts_name isUnicodeIdentifierStart/1=char.starts_name
            isJavaIdentifierPart/1=char.is_in_name isIdentifierIgnorable/1=char.is_unseen isBmpCodePoint/1=char.is_basic digit/2=char.digit forDigit/2=char.from_digit""");
        ops("java.lang.Integer java.lang.Long java.lang.Short java.lang.Byte java.lang.Double java.lang.Float java.lang.Boolean", """
            compare/2=compare compareTo/1=compare toString/1=text valueOf/1=same_value hashCode/1=hash
            intValue/0=num.to_i32 longValue/0=num.to_i64 doubleValue/0=num.to_f64 floatValue/0=num.to_f32
            booleanValue/0=same_value byteValue/0=num.to_i8 shortValue/0=num.to_i16 sum/2=num.add max/2=math.max min/2=math.min
            signum/1=int.signum bitCount/1=int.bit_count toHexString/1=int.hex toBinaryString/1=int.binary
            numberOfTrailingZeros/1=int.trailing_zeros numberOfLeadingZeros/1=int.leading_zeros
            isNaN/1=float.is_nan isNaN/0=float.is_nan isInfinite/1=float.is_infinite isInfinite/0=float.is_infinite
            rotateLeft/2=int.rotate_left
            rotateRight/2=int.rotate_right highestOneBit/1=int.highest_one doubleToLongBits/1=float.bits
            doubleToRawLongBits/1=float.bits floatToIntBits/1=float.bits floatToRawIntBits/1=float.bits
            longBitsToDouble/1=float.from_bits intBitsToFloat/1=float.from_bits logicalXor/2=bool.xor logicalAnd/2=bool.and logicalOr/2=bool.or
            isFinite/1=float.is_finite toOctalString/1=int.octal toString/2=int.text_radix reverse/1=int.reverse_bits
            reverseBytes/1=int.swap_bytes lowestOneBit/1=int.lowest_one compareUnsigned/2=int.compare_unsigned
            divideUnsigned/2=int.div_unsigned remainderUnsigned/2=int.rem_unsigned toUnsignedString/1=int.text_unsigned
            parseUnsignedInt/1=int.parse_unsigned parseUnsignedLong/1=int.parse_unsigned parseUnsignedInt/2=int.parse_unsigned
            parseUnsignedLong/2=int.parse_unsigned
            toUnsignedLong/1=int.widen_unsigned toUnsignedInt/1=int.widen_unsigned""");
        ops("java.lang.Number", """
            intValue/0=num.to_i32 longValue/0=num.to_i64 doubleValue/0=num.to_f64 floatValue/0=num.to_f32
            byteValue/0=num.to_i8 shortValue/0=num.to_i16""");
        ops("java.lang.Integer java.lang.Long java.lang.Short java.lang.Byte", """
            parseInt/1=int.parse parseLong/1=int.parse parseShort/1=int.parse parseByte/1=int.parse valueOf/1s=int.parse
            parseInt/2=int.parse_radix parseLong/2=int.parse_radix parseShort/2=int.parse_radix parseByte/2=int.parse_radix
            valueOf/2=int.parse_radix""");
        ops("java.lang.Double java.lang.Float", "parseDouble/1=float.parse parseFloat/1=float.parse valueOf/1s=float.parse");
        ops("java.lang.Boolean", "parseBoolean/1=bool.parse valueOf/1s=bool.parse");
        ops("java.lang.Math java.lang.StrictMath", """
            abs/1=math.abs min/2=math.min max/2=math.max sqrt/1=math.sqrt pow/2=math.pow floor/1=math.floor
            ceil/1=math.ceil round/1=math.round rint/1=math.rint sin/1=math.sin cos/1=math.cos tan/1=math.tan
            atan/1=math.atan atan2/2=math.atan2 asin/1=math.asin acos/1=math.acos exp/1=math.exp log/1=math.log
            log10/1=math.log10 hypot/2=math.hypot cbrt/1=math.cbrt floorDiv/2=math.floor_div floorMod/2=math.floor_mod
            signum/1=math.signum toRadians/1=math.to_radians toDegrees/1=math.to_degrees clamp/3=math.clamp
            addExact/2=math.add_exact multiplyExact/2=math.mul_exact subtractExact/2=math.sub_exact
            negateExact/1=math.neg_exact incrementExact/1=math.add_exact+1 decrementExact/1=math.sub_exact+1
            toIntExact/1=math.narrow_exact sinh/1=math.sinh cosh/1=math.cosh tanh/1=math.tanh log1p/1=math.ln_1p
            expm1/1=math.exp_m1 nextUp/1=math.next_up nextDown/1=math.next_down fma/3=math.mul_add multiplyHigh/2=math.mul_high
            unsignedMultiplyHigh/2=math.mul_high_unsigned copySign/2=math.copysign ceilDiv/2=math.ceil_div absExact/1=math.abs_exact""");
        String collection = """
            size/0=len isEmpty/0=is_empty clear/0=clear contains/1=has addAll/1=add_all addAll/2=list.insert_all removeIf/1=remove_if
            forEach/1=for_each stream/0=stream parallelStream/0=stream iterator/0=iter removeAll/1=remove_all retainAll/1=retain_all
            containsAll/1=has_all toString/0=text equals/1=equals hashCode/0=hash toArray/1=to_array toArray/0=to_array""";
        ops("java.util.List java.util.ArrayList java.util.Collection java.util.AbstractList java.util.AbstractCollection java.util.Vector java.lang.Iterable java.util.Set java.util.HashSet java.util.LinkedHashSet java.util.TreeSet java.util.SortedSet java.util.NavigableSet java.util.AbstractSet java.util.EnumSet java.util.Deque java.util.ArrayDeque java.util.Queue java.util.PriorityQueue java.util.LinkedList java.util.Stack java.util.SequencedCollection java.util.AbstractSequentialList java.util.AbstractQueue java.util.concurrent.CopyOnWriteArrayList java.util.concurrent.CopyOnWriteArraySet java.util.concurrent.ConcurrentSkipListSet java.util.concurrent.ConcurrentLinkedQueue java.util.concurrent.ConcurrentLinkedDeque",
                collection);
        ops("java.util.List java.util.ArrayList java.util.AbstractList java.util.Collection java.util.LinkedList java.util.Vector java.util.concurrent.CopyOnWriteArrayList", """
            add/1=list.push add/2=list.insert get/1=list.get set/2=list.set remove/1i=list.remove_at
            remove/1=list.remove indexOf/1=list.index_of lastIndexOf/1=list.last_index_of sort/1=list.sort
            subList/2=list.sub getFirst/0=list.first getLast/0=list.last removeFirst/0=list.remove_first
            removeLast/0=list.remove_last reversed/0=list.reversed addFirst/1=list.push_first addLast/1=list.push
            copyOf/1=list.frozen_copy of/v=list.of listIterator/0=iter ensureCapacity/1=list.reserve
            replaceAll/1=list.replace_all trimToSize/0=list.trim""");
        ops("java.util.Deque java.util.ArrayDeque java.util.Queue java.util.PriorityQueue java.util.LinkedList java.util.AbstractQueue java.util.SequencedCollection java.util.concurrent.ConcurrentLinkedQueue java.util.concurrent.ConcurrentLinkedDeque", """
            push/1=deque.push_front pop/0=deque.pop_front offer/1=deque.offer offerLast/1=deque.offer add/1=deque.offer
            addLast/1=deque.push_back addFirst/1=deque.push_front offerFirst/1=deque.offer_front poll/0=deque.poll_front
            pollFirst/0=deque.poll_front pollLast/0=deque.poll_back peek/0=deque.peek_front peekFirst/0=deque.peek_front
            peekLast/0=deque.peek_back element/0=deque.first getFirst/0=deque.first getLast/0=deque.last
            removeFirst/0=deque.pop_front removeLast/0=deque.pop_back remove/0=deque.pop_front remove/1=deque.remove
            descendingIterator/0=deque.iter_back""");
        ops("java.util.Stack", "push/1=list.push_value pop/0=list.remove_last peek/0=list.last empty/0=is_empty");
        ops("java.util.Vector", """
            addElement/1=list.push elementAt/1=list.get firstElement/0=list.first lastElement/0=list.last removeAllElements/0=clear
            removeElementAt/1=list.remove_at removeElement/1=list.remove elements/0=iter""");
        ops("java.util.Hashtable java.util.concurrent.ConcurrentHashMap", "contains/1=map.has_value");
        ops("java.util.Enumeration", "hasMoreElements/0=iter.has_next nextElement/0=iter.next");
        ops("java.util.Set java.util.HashSet java.util.LinkedHashSet java.util.TreeSet java.util.SortedSet java.util.NavigableSet java.util.EnumSet java.util.AbstractSet java.util.concurrent.CopyOnWriteArraySet java.util.concurrent.ConcurrentSkipListSet", """
            add/1=set.add remove/1=set.remove first/0=set.first last/0=set.last of/v=set.of copyOf/1=set.frozen_copy
            floor/1=set.floor ceiling/1=set.ceiling higher/1=set.higher lower/1=set.lower pollFirst/0=set.poll_first
            pollLast/0=set.poll_last headSet/1=set.head tailSet/1=set.tail noneOf/1=set.new_tree allOf/1=set.all_of
            complementOf/1=set.enum_rest range/2=set.enum_range subSet/2=set.range subSet/4=set.range headSet/2=set.head tailSet/2=set.tail of/1=set.enum_of of/2=set.enum_of of/3=set.enum_of of/4=set.enum_of""");
        ops("java.util.Map java.util.SequencedMap java.util.HashMap java.util.LinkedHashMap java.util.TreeMap java.util.SortedMap java.util.NavigableMap java.util.EnumMap java.util.AbstractMap java.util.concurrent.ConcurrentHashMap java.util.concurrent.ConcurrentMap java.util.concurrent.ConcurrentNavigableMap java.util.concurrent.ConcurrentSkipListMap java.util.Hashtable java.util.WeakHashMap", """
            size/0=len isEmpty/0=is_empty clear/0=clear containsKey/1=map.has containsValue/1=map.has_value
            get/1=map.get getOrDefault/2=map.get_or put/2=map.put putIfAbsent/2=map.put_if_absent remove/1=map.remove
            computeIfAbsent/2=map.compute_if_absent computeIfPresent/2=map.compute_if_present compute/2=map.compute
            merge/3=map.merge keySet/0=map.keys values/0=map.values entrySet/0=map.entries putAll/1=map.put_all
            forEach/1=map.for_each firstKey/0=map.first_key lastKey/0=map.last_key headMap/1=map.head
            tailMap/1=map.tail firstEntry/0=map.first_entry lastEntry/0=map.last_entry floorKey/1=map.floor_key
            ceilingKey/1=map.ceiling_key higherKey/1=map.higher_key lowerKey/1=map.lower_key
            floorEntry/1=map.floor_entry ceilingEntry/1=map.ceiling_entry pollFirstEntry/0=map.poll_first
            of/v=map.of entry/2=entry.new copyOf/1=map.frozen_copy toString/0=text equals/1=equals hashCode/0=hash
            replaceAll/1=map.replace_all headMap/2=map.head tailMap/2=map.tail subMap/2=map.range subMap/4=map.range
            navigableKeySet/0=map.keys lowerEntry/1=map.lower_entry higherEntry/1=map.higher_entry pollLastEntry/0=map.poll_last""");
        ops("java.util.Map.Entry java.util.AbstractMap.SimpleEntry java.util.AbstractMap.SimpleImmutableEntry", """
            getKey/0=entry.key getValue/0=entry.value setValue/1=entry.set comparingByKey/0=cmp.by_key
            comparingByValue/0=cmp.by_value comparingByValue/1=cmp.by_value_with comparingByKey/1=cmp.by_key_with
            toString/0=text equals/1=equals hashCode/0=hash""");
        ops("java.util.Optional java.util.OptionalInt java.util.OptionalDouble java.util.OptionalLong", """
            of/1=opt.some empty/0=opt.none ofNullable/1=opt.of_nullable isPresent/0=opt.is_some isEmpty/0=opt.is_none
            get/0=opt.get orElseThrow/0=opt.get getAsInt/0=opt.get getAsDouble/0=opt.get getAsLong/0=opt.get
            orElse/1=opt.or_else orElseGet/1=opt.or_else_get orElseThrow/1=opt.or_else_throw map/1=opt.map
            filter/1=opt.filter ifPresent/1=opt.if_some flatMap/1=opt.flat_map ifPresentOrElse/2=opt.if_some_or or/1=opt.or
            toString/0=text equals/1=equals stream/0=opt.stream""");
        ops("java.util.stream.Stream java.util.stream.IntStream java.util.stream.LongStream java.util.stream.DoubleStream java.util.stream.BaseStream", """
            filter/1=stream.filter map/1=stream.map mapToInt/1=stream.map mapToLong/1=stream.map mapToDouble/1=stream.map
            mapToObj/1=stream.map flatMap/1=stream.flat_map sorted/0=stream.sorted sorted/1=stream.sorted_by
            distinct/0=stream.distinct limit/1=stream.limit skip/1=stream.skip reduce/2=stream.fold reduce/3=stream.fold reduce/1=stream.reduce
            sum/0=stream.sum average/0=stream.average count/0=stream.count anyMatch/1=stream.any allMatch/1=stream.all
            noneMatch/1=stream.none findFirst/0=stream.first findAny/0=stream.first min/0=stream.min max/0=stream.max
            min/1=stream.min_by max/1=stream.max_by collect/1=stream.collect toList/0=stream.to_frozen_list
            forEach/1=stream.for_each forEachOrdered/1=stream.for_each boxed/0=stream.same toArray/0=stream.to_array toArray/1=stream.to_array
            range/2=stream.range rangeClosed/2=stream.range_closed of/v=stream.of_items of/1=stream.of_items peek/1=stream.peek
            iterate/2=stream.iterate iterate/3=stream.iterate_while generate/1=stream.generate asDoubleStream/0=stream.to_f64 asLongStream/0=stream.to_i64
            takeWhile/1=stream.take_while dropWhile/1=stream.drop_while concat/2=stream.chain iterator/0=stream.iter empty/0=stream.empty
            parallel/0=stream.same sequential/0=stream.same unordered/0=stream.same flatMapToInt/1=stream.flat_map
            flatMapToObj/1=stream.flat_map flatMapToDouble/1=stream.flat_map flatMapToLong/1=stream.flat_map""");
        ops("java.util.stream.Collectors", """
            toList/0=into.list toUnmodifiableList/0=into.list toSet/0=into.set joining/0=into.text joining/1=into.text joining/3=into.text groupingBy/1=into.groups
            groupingBy/2=into.groups groupingBy/3=into.groups partitioningBy/1=into.halves partitioningBy/2=into.halves
            counting/0=into.count summingInt/1=into.sum summingLong/1=into.sum summingDouble/1=into.sum
            averagingInt/1=into.average averagingDouble/1=into.average averagingLong/1=into.average filtering/2=into.filtering
            reducing/2=into.fold reducing/3=into.fold collectingAndThen/2=into.then toMap/2=into.map toMap/3=into.map toMap/4=into.map
            toUnmodifiableMap/2=into.map toUnmodifiableMap/3=into.map toUnmodifiableSet/0=into.set
            mapping/2=into.mapping toCollection/1=into.collection minBy/1=into.min_by maxBy/1=into.max_by""");
        ops("java.util.Arrays", """
            toString/1=array.text sort/1=array.sort sort/2=array.sort_by fill/2=array.fill asList/v=array.to_list
            copyOf/2=array.copy_of copyOfRange/3=array.copy_range equals/2=array.equals stream/1=array.stream
            hashCode/1=hash deepHashCode/1=hash deepToString/1=array.text deepEquals/2=array.equals sort/3=array.sort_range fill/4=array.fill_range binarySearch/2=list.binary_search
            binarySearch/4=list.binary_search_range sort/4=array.sort_range_by""");
        ops("java.util.Collections", """
            sort/1=list.sort_natural sort/2=list.sort reverse/1=list.reverse max/1=list.max min/1=list.min max/2=list.max_by
            min/2=list.min_by frequency/2=list.frequency swap/3=list.swap unmodifiableList/1=list.view emptyList/0=list.of
            unmodifiableMap/1=list.view unmodifiableSet/1=list.view unmodifiableCollection/1=list.view
            reverseOrder/0=cmp.reverse reverseOrder/1=cmp.reversed emptyMap/0=map.of emptySet/0=set.of
            singletonList/1=list.of addAll/v=list.push_all nCopies/2=list.copies shuffle/2=list.shuffle
            binarySearch/2=list.binary_search binarySearch/3=list.binary_search_by singleton/1=set.of singletonMap/2=map.of
            synchronizedList/1=same_value synchronizedMap/1=same_value synchronizedSet/1=same_value
            synchronizedCollection/1=same_value unmodifiableSortedMap/1=list.view unmodifiableSortedSet/1=list.view enumeration/1=iter rotate/2=list.rotate fill/2=list.fill disjoint/2=list.disjoint""");
        ops("java.util.Comparator", """
            comparing/1=cmp.by comparingInt/1=cmp.by comparingLong/1=cmp.by comparingDouble/1=cmp.by comparing/2=cmp.by_with
            thenComparing/1=cmp.then thenComparingInt/1=cmp.then thenComparingLong/1=cmp.then thenComparingDouble/1=cmp.then
            thenComparing/2=cmp.then_with reversed/0=cmp.reversed naturalOrder/0=cmp.natural reverseOrder/0=cmp.reverse
            nullsFirst/1=cmp.nulls_first nullsLast/1=cmp.nulls_last compare/2=call""");
        ops("java.lang.StringBuilder java.lang.StringBuffer java.lang.AbstractStringBuilder", """
            append/1=sb.push appendCodePoint/1=sb.push append/3=sb.push_range length/0=str.len toString/0=sb.text insert/2=sb.insert
            reverse/0=sb.reverse setLength/1=sb.set_len charAt/1=str.char_at setCharAt/2=sb.set_char
            deleteCharAt/1=sb.delete_at delete/2=sb.delete indexOf/1=str.index_of isEmpty/0=str.is_empty
            replace/3=sb.replace lastIndexOf/1=str.last_index_of substring/2=str.sub substring/1=str.sub_from
            ensureCapacity/1=list.reserve trimToSize/0=list.trim""");
        ops("java.lang.Appendable", "append/1=sb.push append/3=sb.push_range");
        ops("java.lang.System", """
            nanoTime/0=time.nanos currentTimeMillis/0=time.millis exit/1=sys.exit arraycopy/5=array.copy
            identityHashCode/1=identity lineSeparator/0=sys.newline getenv/1=sys.env gc/0=sys.gc""");
        ops("java.util.Random", """
            nextInt/0=rand.next_i32 nextInt/1=rand.below nextInt/2=rand.between nextDouble/0=rand.next_f64
            nextBoolean/0=rand.next_bool nextLong/0=rand.next_i64 nextGaussian/0=rand.gaussian""");
        ops("java.util.random.RandomGenerator", """
            nextInt/0=rand.next_i32 nextInt/1=rand.below nextInt/2=rand.between nextDouble/0=rand.next_f64
            nextBoolean/0=rand.next_bool nextLong/0=rand.next_i64 getDefault/0=rand.new""");
        ops("java.lang.Thread", """
            sleep/1=time.sleep yield/0=time.yield onSpinWait/0=time.spin start/0=thread.start join/0=thread.join
            join/1=thread.join""");
        ops("java.util.concurrent.atomic.AtomicInteger java.util.concurrent.atomic.AtomicLong java.util.concurrent.atomic.AtomicBoolean", """
            get/0=atomic.load getPlain/0=atomic.load getAcquire/0=atomic.load set/1=atomic.store lazySet/1=atomic.store
            getAndSet/1=atomic.swap compareAndSet/2=atomic.exchange weakCompareAndSet/2=atomic.exchange""");
        ops("java.util.concurrent.atomic.AtomicInteger java.util.concurrent.atomic.AtomicLong", """
            getAndIncrement/0=atomic.add+1 getAndAdd/1=atomic.add getAndDecrement/0=atomic.sub+1
            incrementAndGet/0=atomic.added+1 addAndGet/1=atomic.added decrementAndGet/0=atomic.taken+1
            getAndUpdate/1=atomic.update updateAndGet/1=atomic.updated getAndAccumulate/2=atomic.join
            accumulateAndGet/2=atomic.joined""");
        ops("java.util.concurrent.atomic.AtomicInteger", "intValue/0=atomic.load");
        ops("java.util.concurrent.atomic.AtomicLong", "longValue/0=atomic.load");
        ops("java.util.concurrent.Executor java.util.concurrent.ExecutorService java.util.concurrent.ForkJoinPool", """
            submit/1=pool.submit execute/1=pool.submit invokeAll/1=pool.all shutdown/0=pool.shutdown
            close/0=pool.wait awaitTermination/2=pool.wait""");
        ops("java.util.concurrent.Executors", """
            newFixedThreadPool/1=pool.new newCachedThreadPool/0=pool.new newWorkStealingPool/0=pool.new newWorkStealingPool/1=pool.new
            newVirtualThreadPerTaskExecutor/0=pool.new""");
        ops("java.util.concurrent.ForkJoinPool", "commonPool/0=pool.new");
        ops("java.util.concurrent.Future", "get/0=task.join");
        ops("java.util.concurrent.CompletableFuture", """
            supplyAsync/1=task.run runAsync/1=task.run supplyAsync/2=task.run_by runAsync/2=task.run_by get/0=task.join
            join/0=task.join completedFuture/1=task.done allOf/1=task.all_of thenApply/1=task.then thenAccept/1=task.then
            thenRun/1=task.then thenApplyAsync/1=task.then thenAcceptAsync/1=task.then thenRunAsync/1=task.then
            thenApplyAsync/2=task.then thenAcceptAsync/2=task.then thenRunAsync/2=task.then thenCompose/1=task.then_task
            thenCombine/2=task.with thenAcceptBoth/2=task.with thenCombineAsync/2=task.with""");
        ops("java.util.Scanner", """
            nextInt/0=input.next_i32 nextLine/0=input.next_line hasNextLine/0=input.has_line hasNextInt/0=input.has_i32
            next/0=input.next_word hasNext/0=input.has_word nextDouble/0=input.next_f64 close/0=input.close
            nextLong/0=input.next_i64 hasNextDouble/0=input.has_f64""");
        ops("java.io.BufferedReader", "readLine/0=input.line close/0=input.close");
        ops("java.lang.Throwable", """
            getMessage/0=exc.message getCause/0=exc.cause toString/0=exc.text getSuppressed/0=exc.suppressed
            addSuppressed/1=exc.add_suppressed initCause/1=exc.init_cause printStackTrace/0=exc.print
            getLocalizedMessage/0=exc.message""");
        ops("java.util.Iterator java.util.ListIterator", """
            hasNext/0=iter.has_next next/0=iter.next remove/0=iter.remove set/1=iter.set nextIndex/0=iter.index
            forEachRemaining/1=iter.for_each""");
        ops("java.util.function.Function java.util.function.UnaryOperator java.util.function.IntUnaryOperator java.util.function.LongUnaryOperator java.util.function.DoubleUnaryOperator", """
            andThen/1=fn.and_then compose/1=fn.compose identity/0=fn.identity""");
        ops("java.util.function.BiFunction java.util.function.BinaryOperator", "andThen/1=fn.and_then maxBy/1=fn.max_by minBy/1=fn.min_by");
        ops("java.util.function.Consumer java.util.function.IntConsumer java.util.function.LongConsumer java.util.function.DoubleConsumer", "andThen/1=fn.both");
        ops("java.util.function.Predicate java.util.function.IntPredicate java.util.function.LongPredicate java.util.function.DoublePredicate java.util.function.BiPredicate",
                "negate/0=fn.not and/1=fn.and or/1=fn.or not/1=fn.not isEqual/1=fn.is_equal");
        ops("java.util.concurrent.TimeUnit", "sleep/1=time.sleep");
        // `a<b<c` is the operation a on what b gives for what c gives.
        ops("com.fasterxml.jackson.databind.JsonNode com.fasterxml.jackson.core.TreeNode", """
            get/1=json.get get/1i=json.get_at path/1=json.path path/1i=json.path_at has/1=json.has has/1i=json.has_at
            hasNonNull/1=json.has_value hasNonNull/1i=json.has_value_at isMissingNode/0=json.is_missing
            isTextual/0=json.is_text isObject/0=json.is_object isArray/0=json.is_array isNumber/0=json.is_number
            isInt/0=json.is_int isLong/0=json.is_int isIntegralNumber/0=json.is_int isDouble/0=json.is_float
            isFloatingPointNumber/0=json.is_float isBoolean/0=json.is_bool isNull/0=json.is_null
            isContainerNode/0=json.is_container size/0=json.len isEmpty/0=json.is_empty textValue/0=json.str
            asText/0=json.text asText/1=json.text_or asInt/0=json.i32 asInt/1=json.i32_or intValue/0=json.i32
            asLong/0=json.i64 asLong/1=json.i64_or longValue/0=json.i64 asDouble/0=json.f64 asDouble/1=json.f64_or
            doubleValue/0=json.f64 asBoolean/0=json.bool asBoolean/1=json.bool_or booleanValue/0=json.bool
            canConvertToInt/0=json.fits_i32 getNodeType/0=json.kind
            deepCopy/0=json.copy toPrettyString/0=json.pretty fields/0=iter<map.entries<json.object
            properties/0=map.entries<json.object fieldNames/0=iter<map.keys<json.object
            elements/0=iter<json.array iterator/0=iter<json.array""");
        ops("com.fasterxml.jackson.databind.ObjectMapper", """
            readTree/String=json.parse readTree/File=json.read writeValueAsString/Object=text""");
        ops("com.fasterxml.jackson.databind.node.TextNode com.fasterxml.jackson.databind.node.IntNode"
                + " com.fasterxml.jackson.databind.node.LongNode com.fasterxml.jackson.databind.node.DoubleNode"
                + " com.fasterxml.jackson.databind.node.BooleanNode", "valueOf/1=json.of");
        ops("java.math.BigInteger", """
            valueOf/1=big.of add/1=big.add subtract/1=big.sub multiply/1=big.mul divide/1=big.div remainder/1=big.rem
            mod/1=big.mod pow/1=big.pow negate/0=big.neg abs/0=big.abs signum/0=big.sign compareTo/1=compare
            longValue/0=big.i64 intValue/0=big.i32 doubleValue/0=big.f64 bitLength/0=big.bits equals/1=equals
            hashCode/0=hash toString/0=text min/1=big.min max/1=big.max shiftLeft/1=big.shl shiftRight/1=big.shr
            gcd/1=big.gcd longValueExact/0=big.exact_i64 intValueExact/0=big.exact_i32 modPow/2=big.mod_pow sqrt/0=big.sqrt
            and/1=big.and or/1=big.or xor/1=big.xor not/0=big.not testBit/1=big.bit toString/1=big.to_radix""");
        ops("java.util.UUID", """
            fromString/1=uuid.parse randomUUID/0=uuid.random getMostSignificantBits/0=uuid.high getLeastSignificantBits/0=uuid.low
            version/0=uuid.version toString/0=text equals/1=equals hashCode/0=hash compareTo/1=compare""");
        ops("java.util.regex.Pattern", """
            compile/1=regex.new compile/2=regex.new matcher/1=matcher.new matches/2=regex.matches split/1=regex.split
            split/2=regex.split_limit pattern/0=regex.text toString/0=regex.text quote/1=regex.quote""");
        ops("java.util.regex.Matcher java.util.regex.MatchResult", """
            matches/0=matcher.matches lookingAt/0=matcher.begins find/0=matcher.find group/0=matcher.group group/1i=matcher.group
            group/1s=matcher.named start/0=matcher.start start/1=matcher.start end/0=matcher.end end/1=matcher.end
            groupCount/0=matcher.groups replaceAll/1s=matcher.replace_all replaceAll/1=matcher.replace_with replaceFirst/1s=matcher.replace_first
            results/0=matcher.all quoteReplacement/1=regex.as_it_is appendReplacement/2=matcher.append
            appendTail/1=matcher.append_rest""");
        ops("java.nio.file.Path", """
            of/v=path.of resolve/1=path.join resolveSibling/1=path.sibling getParent/0=path.parent
            getFileName/0=path.name toString/0=path.text toFile/0=same_value startsWith/1=path.starts_with
            endsWith/1=path.ends_with isAbsolute/0=path.is_absolute toAbsolutePath/0=path.absolute compareTo/1=compare
            toRealPath/v=fs.canonicalize normalize/0=path.normal relativize/1=path.way getNameCount/0=path.count
            getName/1=path.at subpath/2=path.part getRoot/0=path.root""");
        ops("java.nio.file.Paths", "get/v=path.of");
        ops("java.io.File", """
            toPath/0=same_value getName/0=path.text<path.name getPath/0=path.text toString/0=path.text exists/0=fs.exists
            isDirectory/0=fs.is_dir isFile/0=fs.is_file getParentFile/0=path.parent isAbsolute/0=path.is_absolute
            getAbsoluteFile/0=path.absolute getAbsolutePath/0=path.text<path.absolute length/0=fs.length lastModified/0=fs.changed
            delete/0=fs.removed mkdir/0=fs.dir_made mkdirs/0=fs.dirs_made""");
        ops("java.nio.file.Files", """
            exists/v=fs.exists isDirectory/v=fs.is_dir isRegularFile/v=fs.is_file readString/1=fs.read_text
            readAllLines/v=fs.read_lines readAllBytes/1=fs.read_bytes list/1=fs.list writeString/v=fs.write_text write/v=fs.write_lines
            createDirectories/v=fs.create_dir_all createDirectory/v=fs.create_dir delete/1=fs.remove_any deleteIfExists/1=fs.remove_there
            newBufferedReader/v=lines.of<fs.read_text size/1=fs.size isSymbolicLink/1=fs.is_symlink readSymbolicLink/1=fs.read_link
            isSameFile/2=fs.is_same newDirectoryStream/1=fs.entries""");
    }

    /**
     * Whether the program takes elements from a {@code Stack}, which has a failure of its own where
     * there are none: the last element of any other list is then asked for by another operation.
     */
    static boolean stacks;

    /** The operation that a library method is, or null. */
    static String operation(MethodSymbol m) {
        String found = tabled(m);
        return found == null || !stacks || m.owner.name.contentEquals("Stack") ? found : switch (found) {
            case "list.remove_last" -> "deque.pop_back";
            case "list.last" -> "deque.last";
            default -> found;
        };
    }

    private static String tabled(MethodSymbol m) {
        String owner = ((ClassSymbol) m.owner).getQualifiedName().toString();
        int n = m.type.getParameterTypes().size();
        String key = owner + "." + m.name + "/";
        if (n == 1 && m.type.getParameterTypes().head.isPrimitive() && OPS.containsKey(key + "1i")) {
            return OPS.get(key + "1i");
        }
        if (n == 1 && m.type.getParameterTypes().head.tsym.getQualifiedName().contentEquals("java.lang.String")
                && OPS.containsKey(key + "1s")) {
            return OPS.get(key + "1s");
        }
        // `EnumSet.of(a, b)`; everywhere else `of` takes any number.
        String exact = OPS.get(key + n);
        if (exact != null && !(m.isStatic() && m.name.contentEquals("of") && !owner.equals("java.util.EnumSet")
                && !owner.startsWith("java.util.Optional") && !owner.startsWith("java.util.stream"))) {
            return exact;
        }
        boolean open = m.isVarArgs() || m.isStatic() && m.name.contentEquals("of");
        return open ? OPS.get(key + "v") : exact;
    }

    /** Lines come from the program's input, or else from texts that it has read. */
    static void lines() {
        types(JavaFrontend.reads ? "Input" : "Lib:Lines", "java.io.BufferedReader");
        ops("java.io.BufferedReader", JavaFrontend.reads ? "readLine/0=input.line close/0=input.close"
                : "readLine/0=lines.next lines/0=stream<lines.all");
    }

    /** The operation that a method of one of the tools is, by the class of what it reads, or null. */
    static String toolOperation(MethodSymbol m) {
        return m.type.getParameterTypes().size() != 1 ? null
                : OPS.get("com.fasterxml.jackson.databind.ObjectMapper." + m.name + "/"
                        + m.type.getParameterTypes().head.tsym.name);
    }

    static boolean isTool(Type t) {
        return t != null && t.tsym instanceof ClassSymbol c && TOOLS.contains(c.getQualifiedName().toString());
    }

    /** Whether the class runs what it is given, and does nothing else with it. */
    static boolean runs(ClassSymbol c) {
        String type = type(c.getQualifiedName().toString());
        return type != null && (type.equals("Task") || type.equals("Lib:Pool"));
    }

    /** The interface of a library's function type, or null. */
    static Type functional(Type t) {
        if (!(t.tsym instanceof ClassSymbol c)) {
            return null;
        }
        String name = c.getQualifiedName().toString();
        return name.startsWith("java.util.function.") || name.equals("java.lang.Runnable")
                || name.equals("java.util.Comparator") || name.equals("java.util.concurrent.Callable") ? t : null;
    }
}
