interface AvatarProps {
  src?: string;
  name: string;
  size?: 'sm' | 'md' | 'lg' | 'xl';
  online?: boolean;
}

const SIZE_CLASSES: Record<NonNullable<AvatarProps['size']>, string> = {
  sm: 'h-9 w-9 rounded-xl text-xs',
  md: 'h-11 w-11 rounded-2xl text-sm',
  lg: 'h-14 w-14 rounded-2xl text-base',
  xl: 'h-16 w-16 rounded-2xl text-lg',
};

export function Avatar({ src, name, size = 'md', online = false }: AvatarProps) {
  const sizeClass = SIZE_CLASSES[size];

  return (
    <div className="relative inline-flex shrink-0">
      {src ? (
        <img
          src={src}
          alt={name}
          className={`${sizeClass} object-cover ring-1 ring-black/5 dark:ring-white/10`}
        />
      ) : (
        <div
          className={`${sizeClass} flex items-center justify-center bg-gradient-to-br from-teal-500 to-emerald-600 font-semibold text-white`}
        >
          {name.slice(0, 1)}
        </div>
      )}
      {online && (
        <span
          className="absolute -bottom-0.5 -right-0.5 h-3 w-3 rounded-full border-2 border-white bg-emerald-500 dark:border-[#161d24]"
          aria-label="在线"
        />
      )}
    </div>
  );
}
