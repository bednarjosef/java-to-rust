package library.java.util;

import java.util.Collection;
import java.util.Map;
import java.util.Set;
import java.util.function.BiConsumer;
import java.util.function.BiFunction;
import java.util.function.Function;

/** The superclass of a program's own hash maps. Being abstract, it stands only for a superclass. */
public abstract class HashMap<K, V> implements Map<K, V>, Cloneable {
    private java.util.HashMap<K, V> entries;

    public HashMap() {
        this.entries = new java.util.HashMap<>();
    }

    public HashMap(int capacity) {
        this.entries = new java.util.HashMap<>(capacity);
    }

    public HashMap(int capacity, float load) {
        this.entries = new java.util.HashMap<>(capacity, load);
    }

    public HashMap(Map<? extends K, ? extends V> others) {
        this.entries = new java.util.HashMap<>(others);
    }

    /** What is in it now, in the library's own map. */
    public final Map<K, V> all() {
        return new java.util.HashMap<>(entries);
    }

    @Override
    @SuppressWarnings("unchecked")
    public Object clone() {
        try {
            HashMap<K, V> copy = (HashMap<K, V>) super.clone();
            copy.entries = new java.util.HashMap<>(entries);
            return copy;
        } catch (CloneNotSupportedException e) {
            throw new InternalError(e);
        }
    }

    @Override
    public V get(Object key) {
        return entries.get(key);
    }

    @Override
    public V getOrDefault(Object key, V other) {
        return entries.getOrDefault(key, other);
    }

    @Override
    public V put(K key, V value) {
        return entries.put(key, value);
    }

    @Override
    public V putIfAbsent(K key, V value) {
        return entries.putIfAbsent(key, value);
    }

    @Override
    public V computeIfAbsent(K key, Function<? super K, ? extends V> make) {
        return entries.computeIfAbsent(key, make);
    }

    @Override
    public V computeIfPresent(K key, BiFunction<? super K, ? super V, ? extends V> change) {
        return entries.computeIfPresent(key, change);
    }

    @Override
    public V compute(K key, BiFunction<? super K, ? super V, ? extends V> change) {
        return entries.compute(key, change);
    }

    @Override
    public V merge(K key, V value, BiFunction<? super V, ? super V, ? extends V> join) {
        return entries.merge(key, value, join);
    }

    @Override
    public V remove(Object key) {
        return entries.remove(key);
    }

    @Override
    public void putAll(Map<? extends K, ? extends V> others) {
        entries.putAll(others);
    }

    @Override
    public boolean containsKey(Object key) {
        return entries.containsKey(key);
    }

    @Override
    public boolean containsValue(Object value) {
        return entries.containsValue(value);
    }

    @Override
    public int size() {
        return entries.size();
    }

    @Override
    public boolean isEmpty() {
        return entries.isEmpty();
    }

    @Override
    public void clear() {
        entries.clear();
    }

    @Override
    public Set<K> keySet() {
        return entries.keySet();
    }

    @Override
    public Collection<V> values() {
        return entries.values();
    }

    @Override
    public Set<Map.Entry<K, V>> entrySet() {
        return entries.entrySet();
    }

    @Override
    public void forEach(BiConsumer<? super K, ? super V> use) {
        entries.forEach(use);
    }

    @Override
    public void replaceAll(BiFunction<? super K, ? super V, ? extends V> change) {
        entries.replaceAll(change);
    }

    @Override
    public boolean equals(Object other) {
        return entries.equals(other);
    }

    @Override
    public int hashCode() {
        return entries.hashCode();
    }

    @Override
    public String toString() {
        return entries.toString();
    }
}
