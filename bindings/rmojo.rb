require 'fiddle/import'

module RMojo
  module Native
    extend Fiddle::Importer
    lib = case RUBY_PLATFORM
          when /mswin|mingw/ then 'rmojo_ffi.dll'
          when /darwin/ then 'librmojo_ffi.dylib'
          else 'librmojo_ffi.so'
          end
    dlload File.expand_path("../ffi/target/release/#{lib}", __dir__)
    extern 'unsigned long long rmojo_compile(const char*, size_t, const char*, size_t, size_t)'
    extern 'int rmojo_call(unsigned long long, void*, size_t, void*)'
    extern 'int rmojo_free(unsigned long long)'
  end

  class Function
    def initialize(source, name, arity)
      raise ArgumentError unless arity.is_a?(Integer) && (0..32).cover?(arity)
      @owner = Thread.current
      @arity = arity
      @id = Native.rmojo_compile(source, source.bytesize, name, name.bytesize, arity)
      raise ArgumentError, 'RMojo compilation failed or cache full' if @id.zero?
    end

    def call(*args)
      check
      raise ArgumentError unless args.size == @arity && args.all? { |x| x.is_a?(Integer) && (-(2**63)...2**63).cover?(x) }
      input = args.pack('q*')
      output = [0].pack('q')
      status = Native.rmojo_call(@id, input, args.size, output)
      raise "RMojo call failed (#{status})" unless status.zero?
      output.unpack1('q')
    end

    def close
      return unless @id
      check
      raise 'RMojo release failed' unless Native.rmojo_free(@id).zero?
      @id = nil
    end

    private

    def check
      raise 'closed function or different thread' unless @id && @owner == Thread.current
    end
  end

  def self.compile(source, name, arity)
    f = Function.new(source, name, arity)
    return f unless block_given?
    begin
      yield f
    ensure
      f.close
    end
  end

  def self.load_file(path, name, arity, &block)
    compile(File.binread(path, 65537), name, arity, &block)
  end

  def self.call(source, name, *args)
    compile(source, name, args.size) { |f| f.call(*args) }
  end
end
